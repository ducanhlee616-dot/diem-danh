use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{hash_map::RandomState, BTreeSet, HashMap},
    hash::{BuildHasher, Hasher},
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tower_http::services::ServeDir;

type Db = Arc<Mutex<Connection>>;

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(temp1);
            d = c; c = b; b = a; a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e); h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g); h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h { out.push_str(&format!("{word:08x}")); }
    out
}

fn hash_password(username: &str, password: &str) -> String {
    let salted = format!("lopnho::v1::{}::{}", username.trim().to_lowercase(), password);
    sha256_hex(salted.as_bytes())
}

fn generate_token(user_id: i64) -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let mut entropy = Vec::with_capacity(64);
    entropy.extend_from_slice(&now.to_le_bytes());
    entropy.extend_from_slice(&user_id.to_le_bytes());
    for i in 0..4u64 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(i ^ (now as u64));
        entropy.extend_from_slice(&hasher.finish().to_le_bytes());
    }
    sha256_hex(&entropy)
}

#[derive(Serialize, Clone)]
struct AuthUser { id: i64, username: String, full_name: String, role: String }
impl AuthUser { fn is_admin(&self) -> bool { self.role == "admin" } }

#[derive(Deserialize)]
struct LoginInput { username: String, password: String }
#[derive(Deserialize)]
struct ChangePwInput { old_password: String, new_password: String }

#[derive(Serialize)]
struct UserInfo {
    id: i64,
    username: String,
    full_name: String,
    role: String,
    phone: String,
    specialty: String,
    pay_rate: i64,
    staff_note: String,
    employment_status: String,
    class_count: i64,
    class_names: Vec<String>,
    taught_sessions: i64,
    cancelled_sessions: i64,
    estimated_salary: i64,
    class_revenue: i64,
}

#[derive(Deserialize)]
struct NewUserInput {
    username: String,
    password: String,
    full_name: String,
    role: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    specialty: String,
    #[serde(default)]
    pay_rate: i64,
    #[serde(default)]
    staff_note: String,
    #[serde(default)]
    employment_status: String,
}

#[derive(Deserialize)]
struct UpdateUserInput {
    full_name: String,
    role: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    specialty: String,
    #[serde(default)]
    pay_rate: i64,
    #[serde(default)]
    staff_note: String,
    #[serde(default)]
    employment_status: String,
}

#[derive(Serialize)]
struct ClassInfo {
    id: i64,
    name: String,
    schedule: String,
    default_rate: i64,
    note: String,
    teacher_id: Option<i64>,
    teacher_name: String,
    student_count: i64,
    paused_student_count: i64,
    session_count: i64,
    cancelled_count: i64,
    revenue: i64,
}

#[derive(Deserialize)]
struct ClassInput {
    name: String,
    #[serde(default)]
    schedule: String,
    #[serde(default)]
    default_rate: i64,
    #[serde(default)]
    note: String,
    teacher_id: Option<i64>,
}

#[derive(Deserialize)]
struct ClassQuery {
    class_id: Option<i64>,
    month: Option<String>,
    teacher_id: Option<i64>,
    token: Option<String>,
}

#[derive(Serialize)]
struct Student {
    id: i64,
    class_id: i64,
    name: String,
    phone: String,
    rate: i64,
    note: String,
    study_status: String,
    leave_note: String,
    active: bool,
}

#[derive(Deserialize)]
struct NewStudent {
    class_id: i64,
    name: String,
    #[serde(default)]
    phone: String,
    rate: i64,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
struct UpdateStudent {
    name: String,
    #[serde(default)]
    phone: String,
    rate: i64,
    #[serde(default)]
    note: String,
    #[serde(default)]
    study_status: String,
    #[serde(default)]
    leave_note: String,
}

#[derive(Deserialize)]
struct StudentStatusInput {
    study_status: String,
    #[serde(default)]
    leave_note: String,
}

#[derive(Serialize)]
struct Session {
    id: i64,
    class_id: i64,
    class_name: String,
    teacher_name: String,
    title: String,
    date: String,
    present: i64,
    excused: i64,
    excused_summary: String,
    total: i64,
    cancelled: bool,
    cancel_reason: String,
}

#[derive(Deserialize)]
struct NewSession { class_id: i64, title: String, date: String }
#[derive(Deserialize)]
struct BatchScheduleInput { class_id: i64, month: String, dates: Vec<String>, #[serde(default)] time_note: String, #[serde(default)] sync_removed: bool }
#[derive(Deserialize)]
struct CopyMonthInput { class_id: Option<i64>, from_month: String, to_month: String }
#[derive(Deserialize)]
struct CancelSessionInput { cancelled: bool, #[serde(default)] reason: String }
#[derive(Deserialize)]
struct Mark {
    present: bool,
    #[serde(default)]
    leave_type: String,
    #[serde(default)]
    note: String,
}

#[derive(Serialize, Clone)]
struct Report {
    id: i64,
    class_name: String,
    name: String,
    phone: String,
    study_status: String,
    rate: i64,
    sessions: i64,
    excused: i64,
    absent: i64,
    total_sessions: i64,
    cancelled_sessions: i64,
    total: i64,
}

#[derive(Serialize)]
struct ClassReportGroup {
    class_id: i64,
    class_name: String,
    teacher_name: String,
    schedule: String,
    total_sessions: i64,
    cancelled_sessions: i64,
    students: Vec<Report>,
    class_present: i64,
    class_excused: i64,
    class_absent: i64,
    class_total: i64,
}

#[derive(Serialize)]
struct StudentClassBreakdown { class_name: String, sessions: i64, excused: i64, absent: i64, rate: i64, total: i64 }

#[derive(Serialize)]
struct StudentTotalReport {
    name: String,
    phone: String,
    class_count: i64,
    present_sessions: i64,
    excused_sessions: i64,
    absent_sessions: i64,
    total_tuition: i64,
    breakdown: Vec<StudentClassBreakdown>,
}

#[derive(Serialize)]
struct OverviewReport {
    by_class: Vec<ClassReportGroup>,
    by_student: Vec<StudentTotalReport>,
    grand_present: i64,
    grand_excused: i64,
    grand_absent: i64,
    grand_total: i64,
}

#[derive(Serialize)]
struct Summary {
    classes: i64,
    students: i64,
    sessions: i64,
    cancelled_sessions: i64,
    attendance: i64,
    revenue: i64,
}
fn clean_month(m: &Option<String>) -> Option<String> {
    m.as_ref().map(|s| s.trim().to_string()).filter(|s| s.len() == 7 && s.as_bytes()[4] == b'-')
}

fn format_period_vn(m: &Option<String>) -> String {
    match m {
        Some(ym) => {
            let p: Vec<&str> = ym.split('-').collect();
            if p.len() == 2 { format!("Tháng {}/{}", p[1], p[0]) } else { ym.clone() }
        }
        None => String::from("Tất cả các tháng"),
    }
}

fn csv_esc(s: &str) -> String { s.replace('"', "\"\"") }

fn normalize_study_status(s: &str) -> &'static str {
    match s.trim() {
        "paused" => "paused",
        "quit" => "quit",
        _ => "studying",
    }
}

fn normalize_emp_status(s: &str) -> &'static str {
    match s.trim() {
        "on_leave" => "on_leave",
        _ => "working",
    }
}

fn has_column(conn: &Connection, table: &str, col: &str) -> bool {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})")).expect("PRAGMA error");
    let cols = stmt.query_map([], |r| r.get::<_, String>(1)).expect("Column read error");
    let found = cols.filter_map(Result::ok).any(|c| c == col);
    found
}

fn ensure_col(conn: &Connection, table: &str, col: &str, col_def: &str) {
    if !has_column(conn, table, col) {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {col_def}"), []).expect("Migration error");
    }
}

fn init_db() -> Connection {
    let db_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "diem_danh.db".to_string());
    if let Some(parent) = std::path::Path::new(&db_path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let db = Connection::open(&db_path).expect("Không mở được SQLite");
    db.execute_batch(
        "PRAGMA journal_mode=WAL;
        PRAGMA synchronous=NORMAL;
        PRAGMA busy_timeout=5000;
        PRAGMA foreign_keys=ON;
        CREATE TABLE IF NOT EXISTS users(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            username TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL,
            full_name TEXT NOT NULL,
            role TEXT NOT NULL DEFAULT 'teacher',
            phone TEXT NOT NULL DEFAULT '',
            specialty TEXT NOT NULL DEFAULT '',
            pay_rate INTEGER NOT NULL DEFAULT 0,
            staff_note TEXT NOT NULL DEFAULT '',
            employment_status TEXT NOT NULL DEFAULT 'working',
            active INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS auth_tokens(
            token TEXT PRIMARY KEY,
            user_id INTEGER NOT NULL REFERENCES users(id),
            created_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS classes(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            schedule TEXT NOT NULL DEFAULT '',
            default_rate INTEGER NOT NULL DEFAULT 0,
            note TEXT NOT NULL DEFAULT '',
            teacher_id INTEGER REFERENCES users(id),
            weekdays TEXT NOT NULL DEFAULT '',
            time_slot TEXT NOT NULL DEFAULT '',
            active INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS class_months(
            class_id INTEGER NOT NULL REFERENCES classes(id),
            month TEXT NOT NULL,
            PRIMARY KEY(class_id, month)
        );
        CREATE TABLE IF NOT EXISTS students(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            class_id INTEGER REFERENCES classes(id),
            name TEXT NOT NULL,
            phone TEXT NOT NULL DEFAULT '',
            rate INTEGER NOT NULL DEFAULT 0,
            note TEXT NOT NULL DEFAULT '',
            study_status TEXT NOT NULL DEFAULT 'studying',
            leave_note TEXT NOT NULL DEFAULT '',
            active INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS sessions(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            class_id INTEGER REFERENCES classes(id),
            title TEXT NOT NULL,
            date TEXT NOT NULL,
            cancelled INTEGER NOT NULL DEFAULT 0,
            cancel_reason TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS attendance(
            student_id INTEGER NOT NULL REFERENCES students(id),
            session_id INTEGER NOT NULL REFERENCES sessions(id),
            present INTEGER NOT NULL DEFAULT 0,
            leave_type TEXT NOT NULL DEFAULT 'unexcused',
            note TEXT NOT NULL DEFAULT '',
            PRIMARY KEY(student_id,session_id)
        );",
    )
    .expect("Không tạo được bảng dữ liệu");

    ensure_col(&db, "users", "phone", "TEXT NOT NULL DEFAULT ''");
    ensure_col(&db, "users", "specialty", "TEXT NOT NULL DEFAULT ''");
    ensure_col(&db, "users", "pay_rate", "INTEGER NOT NULL DEFAULT 0");
    ensure_col(&db, "users", "staff_note", "TEXT NOT NULL DEFAULT ''");
    ensure_col(&db, "users", "employment_status", "TEXT NOT NULL DEFAULT 'working'");

    ensure_col(&db, "classes", "teacher_id", "INTEGER REFERENCES users(id)");
    ensure_col(&db, "classes", "weekdays", "TEXT NOT NULL DEFAULT ''");
    ensure_col(&db, "classes", "time_slot", "TEXT NOT NULL DEFAULT ''");
    let _ = db.execute_batch(
        "CREATE TABLE IF NOT EXISTS class_months(
            class_id INTEGER NOT NULL REFERENCES classes(id),
            month TEXT NOT NULL,
            PRIMARY KEY(class_id, month)
        );"
    );

    ensure_col(&db, "students", "class_id", "INTEGER REFERENCES classes(id)");
    ensure_col(&db, "students", "study_status", "TEXT NOT NULL DEFAULT 'studying'");
    ensure_col(&db, "students", "leave_note", "TEXT NOT NULL DEFAULT ''");

    ensure_col(&db, "sessions", "class_id", "INTEGER REFERENCES classes(id)");
    ensure_col(&db, "sessions", "cancelled", "INTEGER NOT NULL DEFAULT 0");
    ensure_col(&db, "sessions", "cancel_reason", "TEXT NOT NULL DEFAULT ''");

    ensure_col(&db, "attendance", "leave_type", "TEXT NOT NULL DEFAULT 'unexcused'");
    ensure_col(&db, "attendance", "note", "TEXT NOT NULL DEFAULT ''");
    let _ = db.execute("UPDATE attendance SET leave_type='present' WHERE present=1 AND leave_type!='present'", []);

    // Indexes for smooth performance with 30+ classes & concurrent teachers
    let _ = db.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_classes_teacher ON classes(teacher_id, active);
         CREATE INDEX IF NOT EXISTS idx_students_class ON students(class_id, active);
         CREATE INDEX IF NOT EXISTS idx_sessions_class_date ON sessions(class_id, date);
         CREATE INDEX IF NOT EXISTS idx_sessions_date ON sessions(date);
         CREATE INDEX IF NOT EXISTS idx_attendance_session ON attendance(session_id);
         CREATE INDEX IF NOT EXISTS idx_auth_tokens_user ON auth_tokens(user_id);",
    );

    let user_cnt: i64 = db.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).unwrap_or(0);
    if user_cnt == 0 {
        let admin_user = std::env::var("ADMIN_USERNAME").unwrap_or_else(|_| "admin".to_string());
        let admin_pass = std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "admin123".to_string());
        let admin_pw = hash_password(&admin_user, &admin_pass);
        db.execute(
            "INSERT INTO users(username,password_hash,full_name,role,specialty,active) VALUES(?1,?2,'Quản trị viên','admin','Quản lý điều hành',1)",
            params![admin_user.trim().to_lowercase(), admin_pw],
        )
        .expect("Seed admin");
    }

    db
}

fn err() -> (StatusCode, String) { (StatusCode::INTERNAL_SERVER_ERROR, "Không thể xử lý dữ liệu".into()) }

fn extract_token(headers: &HeaderMap, query_token: &Option<String>) -> Option<String> {
    if let Some(hv) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = hv.trim().strip_prefix("Bearer ") {
            if !tok.trim().is_empty() { return Some(tok.trim().to_string()); }
        }
    }
    query_token.as_ref().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

fn authenticate(conn: &Connection, headers: &HeaderMap, query_token: &Option<String>) -> Result<AuthUser, (StatusCode, String)> {
    let Some(tok) = extract_token(headers, query_token) else {
        return Err((StatusCode::UNAUTHORIZED, "Vui lòng đăng nhập để tiếp tục".into()));
    };
    let user = conn
        .query_row(
            "SELECT u.id, u.username, u.full_name, u.role
             FROM auth_tokens t JOIN users u ON u.id = t.user_id
             WHERE t.token = ?1 AND u.active = 1",
            [tok],
            |r| Ok(AuthUser { id: r.get(0)?, username: r.get(1)?, full_name: r.get(2)?, role: r.get(3)? }),
        )
        .optional()
        .map_err(|_| err())?;
    user.ok_or_else(|| (StatusCode::UNAUTHORIZED, "Phiên đăng nhập đã hết hạn, vui lòng đăng nhập lại".into()))
}

fn require_admin(user: &AuthUser) -> Result<(), (StatusCode, String)> {
    if !user.is_admin() {
        return Err((StatusCode::FORBIDDEN, "Chỉ Quản trị viên (Admin) mới có quyền quản lý nhân sự".into()));
    }
    Ok(())
}

fn ensure_class_access(conn: &Connection, user: &AuthUser, class_id: i64) -> Result<(), (StatusCode, String)> {
    let row: Option<Option<i64>> = conn
        .query_row("SELECT teacher_id FROM classes WHERE id=?1 AND active=1", [class_id], |r| r.get(0))
        .optional()
        .map_err(|_| err())?;
    let Some(teacher_id) = row else {
        return Err((StatusCode::BAD_REQUEST, "Không tìm thấy lớp học hợp lệ".into()));
    };
    if !user.is_admin() && teacher_id != Some(user.id) {
        return Err((StatusCode::FORBIDDEN, "Bạn không có quyền truy cập lớp học của giáo viên khác".into()));
    }
    Ok(())
}

fn check_class(conn: &Connection, user: &AuthUser, id: i64) -> Result<(), (StatusCode, String)> {
    ensure_class_access(conn, user, id)
}

async fn auth_login(State(db): State<Db>, Json(input): Json<LoginInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let uname = input.username.trim().to_lowercase();
    if uname.is_empty() || input.password.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Vui lòng nhập tên đăng nhập và mật khẩu".into()));
    }
    let pw_hash = hash_password(&uname, &input.password);
    let conn = db.lock().map_err(|_| err())?;
    let user = conn
        .query_row(
            "SELECT id, username, full_name, role FROM users WHERE lower(username)=?1 AND password_hash=?2 AND active=1",
            params![uname, pw_hash],
            |r| Ok(AuthUser { id: r.get(0)?, username: r.get(1)?, full_name: r.get(2)?, role: r.get(3)? }),
        )
        .optional()
        .map_err(|_| err())?;
    let Some(u) = user else {
        return Err((StatusCode::UNAUTHORIZED, "Tên đăng nhập hoặc mật khẩu không chính xác".into()));
    };
    let tok = generate_token(u.id);
    let now_sec = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    conn.execute("INSERT INTO auth_tokens(token,user_id,created_at) VALUES(?1,?2,?3)", params![tok, u.id, now_sec]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "token": tok, "user": u })))
}

async fn auth_logout(State(db): State<Db>, headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if let Some(tok) = extract_token(&headers, &None) {
        let _ = db.lock().map_err(|_| err())?.execute("DELETE FROM auth_tokens WHERE token=?1", [tok]);
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn auth_me(State(db): State<Db>, headers: HeaderMap) -> Result<Json<AuthUser>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    Ok(Json(authenticate(&conn, &headers, &None)?))
}

async fn auth_change_pw(State(db): State<Db>, headers: HeaderMap, Json(input): Json<ChangePwInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if input.new_password.trim().len() < 4 {
        return Err((StatusCode::BAD_REQUEST, "Mật khẩu mới cần ít nhất 4 ký tự".into()));
    }
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    let old_hash = hash_password(&user.username, &input.old_password);
    let ok: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE id=?1 AND password_hash=?2", params![user.id, old_hash], |r| r.get(0)).map_err(|_| err())?;
    if ok == 0 {
        return Err((StatusCode::BAD_REQUEST, "Mật khẩu hiện tại không đúng".into()));
    }
    let new_hash = hash_password(&user.username, input.new_password.trim());
    conn.execute("UPDATE users SET password_hash=?1 WHERE id=?2", params![new_hash, user.id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/* Batch-aggregated staff query (4 constant queries regardless of number of teachers/classes) */
fn query_staff_list(conn: &Connection, month_opt: &Option<String>, only_uid: Option<i64>) -> Result<Vec<UserInfo>, (StatusCode, String)> {
    let m_str = month_opt.clone().unwrap_or_default();

    let mut class_map: HashMap<i64, Vec<String>> = HashMap::new();
    {
        let mut cs = conn.prepare("SELECT teacher_id, name FROM classes WHERE active=1 AND teacher_id IS NOT NULL ORDER BY id ASC").map_err(|_| err())?;
        let rows = cs.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|_| err())?;
        for (tid, cname) in rows.filter_map(Result::ok) {
            class_map.entry(tid).or_default().push(cname);
        }
    }

    let mut ses_map: HashMap<i64, (i64, i64)> = HashMap::new();
    {
        let mut ss = conn
            .prepare(
                "SELECT c.teacher_id,
                        COALESCE(SUM(CASE WHEN se.cancelled=0 THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN se.cancelled=1 THEN 1 ELSE 0 END), 0)
                 FROM sessions se
                 JOIN classes c ON c.id = se.class_id
                 WHERE c.active = 1 AND c.teacher_id IS NOT NULL
                   AND (?1 = '' OR substr(se.date, 1, 7) = ?1)
                 GROUP BY c.teacher_id",
            )
            .map_err(|_| err())?;
        let rows = ss.query_map([m_str.as_str()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))).map_err(|_| err())?;
        for (tid, taught, canc) in rows.filter_map(Result::ok) {
            ses_map.insert(tid, (taught, canc));
        }
    }

    let mut rev_map: HashMap<i64, i64> = HashMap::new();
    {
        let mut rs = conn
            .prepare(
                "SELECT c.teacher_id, COALESCE(SUM(st.rate), 0)
                 FROM attendance a
                 JOIN students st ON st.id = a.student_id
                 JOIN sessions se ON se.id = a.session_id
                 JOIN classes c ON c.id = se.class_id
                 WHERE c.active = 1 AND c.teacher_id IS NOT NULL
                   AND st.class_id = c.id AND st.active = 1
                   AND se.cancelled = 0 AND a.present = 1
                   AND (?1 = '' OR substr(se.date, 1, 7) = ?1)
                 GROUP BY c.teacher_id",
            )
            .map_err(|_| err())?;
        let rows = rs.query_map([m_str.as_str()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(|_| err())?;
        for (tid, rev) in rows.filter_map(Result::ok) {
            rev_map.insert(tid, rev);
        }
    }

    let mut q = conn
        .prepare(
            "SELECT id, username, full_name, role, phone, specialty, pay_rate, staff_note, employment_status
             FROM users WHERE active = 1
             ORDER BY CASE WHEN role='admin' THEN 0 ELSE 1 END, id ASC",
        )
        .map_err(|_| err())?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?,
                r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?, r.get::<_, String>(7)?, r.get::<_, String>(8)?,
            ))
        })
        .map_err(|_| err())?;

    let mut out = Vec::new();
    for (uid, username, full_name, role, phone, specialty, pay_rate, staff_note, employment_status) in rows.filter_map(Result::ok) {
        if let Some(target_id) = only_uid {
            if uid != target_id { continue; }
        }
        let class_names = class_map.remove(&uid).unwrap_or_default();
        let (taught_sessions, cancelled_sessions) = ses_map.get(&uid).copied().unwrap_or((0, 0));
        let class_revenue = rev_map.get(&uid).copied().unwrap_or(0);
        out.push(UserInfo {
            id: uid,
            username,
            full_name,
            role,
            phone,
            specialty,
            pay_rate,
            staff_note,
            employment_status,
            class_count: class_names.len() as i64,
            class_names,
            taught_sessions,
            cancelled_sessions,
            estimated_salary: taught_sessions * pay_rate,
            class_revenue,
        });
    }
    Ok(out)
}

async fn list_users(State(db): State<Db>, headers: HeaderMap, Query(q_param): Query<ClassQuery>) -> Result<Json<Vec<UserInfo>>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &q_param.token)?;
    let m = clean_month(&q_param.month);
    let only = if user.is_admin() { None } else { Some(user.id) };
    Ok(Json(query_staff_list(&conn, &m, only)?))
}

async fn add_user(State(db): State<Db>, headers: HeaderMap, Json(input): Json<NewUserInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    require_admin(&user)?;

    let uname = input.username.trim().to_lowercase();
    let fname = input.full_name.trim();
    let role = if input.role == "admin" { "admin" } else { "teacher" };
    if uname.len() < 3 || fname.is_empty() || input.password.trim().len() < 4 || input.pay_rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Tên đăng nhập (>=3 ký tự), họ tên, mật khẩu (>=4 ký tự) và mức lương hợp lệ là bắt buộc".into()));
    }
    let dup: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE lower(username)=?1", [uname.as_str()], |r| r.get(0)).map_err(|_| err())?;
    if dup > 0 {
        return Err((StatusCode::BAD_REQUEST, "Tên đăng nhập này đã tồn tại".into()));
    }
    let pw_hash = hash_password(&uname, input.password.trim());
    let emp = normalize_emp_status(&input.employment_status);
    conn.execute(
        "INSERT INTO users(username,password_hash,full_name,role,phone,specialty,pay_rate,staff_note,employment_status,active)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,1)",
        params![uname, pw_hash, fname, role, input.phone.trim(), input.specialty.trim(), input.pay_rate, input.staff_note.trim(), emp],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "id": conn.last_insert_rowid(), "ok": true })))
}

async fn update_user(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>, Json(input): Json<UpdateUserInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    require_admin(&user)?;

    let fname = input.full_name.trim();
    let role = if input.role == "admin" { "admin" } else { "teacher" };
    if fname.is_empty() || input.pay_rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Họ tên và mức thù lao hợp lệ là bắt buộc".into()));
    }
    if id == user.id && role != "admin" {
        return Err((StatusCode::BAD_REQUEST, "Không thể tự hạ quyền Admin của tài khoản đang đăng nhập".into()));
    }
    let uname: String = conn
        .query_row("SELECT username FROM users WHERE id=?1 AND active=1", [id], |r| r.get(0))
        .map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy nhân sự".into()))?;
    let emp = normalize_emp_status(&input.employment_status);
    conn.execute(
        "UPDATE users SET full_name=?1, role=?2, phone=?3, specialty=?4, pay_rate=?5, staff_note=?6, employment_status=?7 WHERE id=?8",
        params![fname, role, input.phone.trim(), input.specialty.trim(), input.pay_rate, input.staff_note.trim(), emp, id],
    ).map_err(|_| err())?;
    if !input.password.trim().is_empty() {
        if input.password.trim().len() < 4 {
            return Err((StatusCode::BAD_REQUEST, "Mật khẩu đặt lại cần ít nhất 4 ký tự".into()));
        }
        let pw_hash = hash_password(&uname, input.password.trim());
        conn.execute("UPDATE users SET password_hash=?1 WHERE id=?2", params![pw_hash, id]).map_err(|_| err())?;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn remove_user(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    require_admin(&user)?;
    if id == user.id {
        return Err((StatusCode::BAD_REQUEST, "Không thể xóa tài khoản đang đăng nhập".into()));
    }
    conn.execute("UPDATE users SET active=0 WHERE id=?1", [id]).map_err(|_| err())?;
    conn.execute("DELETE FROM auth_tokens WHERE user_id=?1", [id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn export_staff(State(db): State<Db>, headers: HeaderMap, Query(q_param): Query<ClassQuery>) -> Result<Response, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &q_param.token)?;
    require_admin(&user)?;
    let m = clean_month(&q_param.month);
    let period_vn = format_period_vn(&m);
    let staff = query_staff_list(&conn, &m, None)?;

    let mut csv = String::new();
    csv.push_str(&format!("\"BẢNG QUẢN LÝ NHÂN SỰ & CÔNG GIẢNG DẠY GIÁO VIÊN\",\"Kỳ báo cáo: {}\"\n\n", csv_esc(&period_vn)));
    csv.push_str("\"STT\",\"Họ và tên\",\"Tài khoản\",\"Vai trò\",\"Trạng thái\",\"Số điện thoại\",\"Chuyên môn\",\"Các lớp phụ trách\",\"Số buổi thực dạy\",\"Buổi báo nghỉ ĐX\",\"Thù lao / buổi (VNĐ)\",\"Lương dạy dự kiến (VNĐ)\",\"Học phí lớp thu được (VNĐ)\",\"Ghi chú nhân sự\"\n");
    let mut sum_taught = 0i64;
    let mut sum_salary = 0i64;
    let mut sum_rev = 0i64;
    for (idx, u) in staff.iter().enumerate() {
        sum_taught += u.taught_sessions;
        sum_salary += u.estimated_salary;
        sum_rev += u.class_revenue;
        let role_vn = if u.role == "admin" { "Quản trị viên" } else { "Giáo viên" };
        let emp_vn = if u.employment_status == "on_leave" { "Tạm nghỉ phép" } else { "Đang công tác" };
        csv.push_str(&format!(
            "{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{},{},{},{},{},\"{}\"\n",
            idx + 1, csv_esc(&u.full_name), csv_esc(&u.username), role_vn, emp_vn,
            csv_esc(&u.phone), csv_esc(&u.specialty), csv_esc(&u.class_names.join(", ")),
            u.taught_sessions, u.cancelled_sessions, u.pay_rate, u.estimated_salary, u.class_revenue, csv_esc(&u.staff_note)
        ));
    }
    csv.push_str(&format!(
        "\"\",\"TỔNG CỘNG NHÂN SỰ\",\"\",\"\",\"\",\"\",\"\",\"\",{},\"\",\"\",{},{},\"\"\n",
        sum_taught, sum_salary, sum_rev
    ));
    let filename = match m {
        Some(ms) => format!("attachment; filename=bang-nhan-su-giao-vien-{ms}.csv"),
        None => String::from("attachment; filename=bang-nhan-su-giao-vien.csv"),
    };
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (header::CONTENT_DISPOSITION, filename)], format!("\u{feff}{csv}")).into_response())
}

/* Single-query list_classes (no N+1) */
async fn list_classes(State(db): State<Db>, headers: HeaderMap) -> Result<Json<Vec<ClassInfo>>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.name, c.schedule, c.default_rate, c.note, c.teacher_id,
                    COALESCE(u.full_name, 'Chưa phân công'),
                    (SELECT COUNT(*) FROM students st WHERE st.class_id = c.id AND st.active = 1),
                    (SELECT COUNT(*) FROM students st WHERE st.class_id = c.id AND st.active = 1 AND st.study_status = 'paused'),
                    (SELECT COUNT(*) FROM sessions se WHERE se.class_id = c.id AND se.cancelled = 0),
                    (SELECT COUNT(*) FROM sessions se WHERE se.class_id = c.id AND se.cancelled = 1),
                    (SELECT COALESCE(SUM(st.rate), 0)
                     FROM attendance a
                     JOIN students st ON st.id = a.student_id
                     JOIN sessions se ON se.id = a.session_id
                     WHERE st.class_id = c.id AND se.class_id = c.id
                       AND st.active = 1 AND se.cancelled = 0 AND a.present = 1)
             FROM classes c
             LEFT JOIN users u ON u.id = c.teacher_id AND u.active = 1
             WHERE c.active = 1 AND (?1 = 1 OR c.teacher_id = ?2)
             ORDER BY c.id ASC",
        )
        .map_err(|_| err())?;
    let rows = stmt
        .query_map(params![user.is_admin() as i64, user.id], |r| {
            Ok(ClassInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                schedule: r.get(2)?,
                default_rate: r.get(3)?,
                note: r.get(4)?,
                teacher_id: r.get(5)?,
                teacher_name: r.get(6)?,
                student_count: r.get(7)?,
                paused_student_count: r.get(8)?,
                session_count: r.get(9)?,
                cancelled_count: r.get(10)?,
                revenue: r.get(11)?,
            })
        })
        .map_err(|_| err())?;
    Ok(Json(rows.filter_map(Result::ok).collect()))
}

async fn add_class(State(db): State<Db>, headers: HeaderMap, Json(input): Json<ClassInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    let teacher = if user.is_admin() { input.teacher_id.or(Some(user.id)) } else { Some(user.id) };
    if let Some(tid) = teacher {
        let ok: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE id=?1 AND active=1 AND role IN ('admin','teacher')", [tid], |r| r.get(0)).unwrap_or(0);
        if ok == 0 {
            return Err((StatusCode::BAD_REQUEST, "Người phụ trách được chọn không hợp lệ".into()));
        }
    }
    if input.name.trim().is_empty() || input.default_rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Tên lớp và học phí không hợp lệ".into()));
    }
    let (wd_str, t_slot) = parse_weekdays_from_schedule(&input.schedule);
    conn.execute(
        "INSERT INTO classes(name,schedule,default_rate,note,teacher_id,weekdays,time_slot,active) VALUES(?1,?2,?3,?4,?5,?6,?7,1)",
        params![input.name.trim(), input.schedule.trim(), input.default_rate, input.note.trim(), teacher, wd_str, t_slot],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "id": conn.last_insert_rowid(), "ok": true })))
}

async fn update_class(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>, Json(input): Json<ClassInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    check_class(&conn, &user, id)?;
    if input.name.trim().is_empty() || input.default_rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Tên lớp và học phí không hợp lệ".into()));
    }
    if user.is_admin() {
        let teacher = input.teacher_id.or(Some(user.id));
        if let Some(tid) = teacher {
            let ok: i64 = conn.query_row("SELECT COUNT(*) FROM users WHERE id=?1 AND active=1 AND role IN ('admin','teacher')", [tid], |r| r.get(0)).unwrap_or(0);
            if ok == 0 {
                return Err((StatusCode::BAD_REQUEST, "Người phụ trách được chọn không hợp lệ".into()));
            }
        }
        let (wd_str, t_slot) = parse_weekdays_from_schedule(&input.schedule);
        conn.execute(
            "UPDATE classes SET name=?1,schedule=?2,default_rate=?3,note=?4,teacher_id=?5,weekdays=?6,time_slot=?7 WHERE id=?8 AND active=1",
            params![input.name.trim(), input.schedule.trim(), input.default_rate, input.note.trim(), teacher, wd_str, t_slot, id],
        ).map_err(|_| err())?;
    } else {
        let (wd_str, t_slot) = parse_weekdays_from_schedule(&input.schedule);
        conn.execute(
            "UPDATE classes SET name=?1,schedule=?2,default_rate=?3,note=?4,weekdays=?5,time_slot=?6 WHERE id=?7 AND active=1",
            params![input.name.trim(), input.schedule.trim(), input.default_rate, input.note.trim(), wd_str, t_slot, id],
        ).map_err(|_| err())?;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn delete_class(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let user = authenticate(&conn, &headers, &None)?;
    check_class(&conn, &user, id)?;
    conn.execute("UPDATE classes SET active=0 WHERE id=?1", [id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn list_students(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<Vec<Student>>, (StatusCode, String)> {
    let cid = q.class_id.ok_or((StatusCode::BAD_REQUEST, "Thiếu class_id".into()))?;
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    check_class(&conn, &u, cid)?;
    let mut st = conn.prepare("SELECT id,class_id,name,phone,rate,note,study_status,leave_note,active FROM students WHERE class_id=?1 AND active=1 ORDER BY name COLLATE NOCASE").map_err(|_| err())?;
    let it = st.query_map([cid], |r| {
        Ok(Student {
            id: r.get(0)?, class_id: r.get(1)?, name: r.get(2)?, phone: r.get(3)?,
            rate: r.get(4)?, note: r.get(5)?, study_status: r.get(6)?, leave_note: r.get(7)?,
            active: r.get::<_, i64>(8)? != 0,
        })
    }).map_err(|_| err())?;
    Ok(Json(it.filter_map(Result::ok).collect()))
}

async fn add_student(State(db): State<Db>, headers: HeaderMap, Json(input): Json<NewStudent>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    check_class(&conn, &u, input.class_id)?;
    if input.name.trim().is_empty() || input.rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Tên học sinh và học phí không hợp lệ".into()));
    }
    conn.execute(
        "INSERT INTO students(class_id,name,phone,rate,note,study_status,leave_note,active) VALUES(?1,?2,?3,?4,?5,'studying','',1)",
        params![input.class_id, input.name.trim(), input.phone.trim(), input.rate, input.note.trim()],
    ).map_err(|_| err())?;
    let sid = conn.last_insert_rowid();
    conn.execute(
        "INSERT OR IGNORE INTO attendance(student_id,session_id,present,leave_type,note) SELECT ?1,id,0,'unexcused','' FROM sessions WHERE class_id=?2",
        params![sid, input.class_id],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "id": sid, "ok": true })))
}

async fn update_student(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>, Json(input): Json<UpdateStudent>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM students WHERE id=?1 AND active=1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy học sinh".into()))?;
    check_class(&conn, &u, cid)?;
    if input.name.trim().is_empty() || input.rate < 0 {
        return Err((StatusCode::BAD_REQUEST, "Thông tin học sinh không hợp lệ".into()));
    }
    let status = normalize_study_status(&input.study_status);
    conn.execute(
        "UPDATE students SET name=?1,phone=?2,rate=?3,note=?4,study_status=?5,leave_note=?6 WHERE id=?7",
        params![input.name.trim(), input.phone.trim(), input.rate, input.note.trim(), status, input.leave_note.trim(), id],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn delete_student(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM students WHERE id=?1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy học sinh".into()))?;
    check_class(&conn, &u, cid)?;
    conn.execute("UPDATE students SET active=0 WHERE id=?1", [id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn set_student_status(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>, Json(input): Json<StudentStatusInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM students WHERE id=?1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy học sinh".into()))?;
    check_class(&conn, &u, cid)?;
    let status = normalize_study_status(&input.study_status);
    conn.execute("UPDATE students SET study_status=?1,leave_note=?2 WHERE id=?3", params![status, input.leave_note.trim(), id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

fn map_session_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: r.get(0)?,
        class_id: r.get(1)?,
        class_name: r.get(2)?,
        teacher_name: r.get(3)?,
        title: r.get(4)?,
        date: r.get(5)?,
        present: r.get(6)?,
        excused: r.get(7)?,
        excused_summary: r.get::<_, Option<String>>(8)?.unwrap_or_default(),
        total: r.get(9)?,
        cancelled: r.get::<_, i64>(10)? != 0,
        cancel_reason: r.get(11)?,
    })
}

/* Single-query list_sessions (no N+1, real excused_summary names) */
async fn list_sessions(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<Vec<Session>>, (StatusCode, String)> {
    let cid = q.class_id.ok_or((StatusCode::BAD_REQUEST, "Thiếu class_id".into()))?;
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    check_class(&conn, &u, cid)?;
    let m = clean_month(&q.month).unwrap_or_default();
    if !m.is_empty() { ensure_recurring_month(&conn, &m, Some(cid)); }
    let mut st = conn
        .prepare(
            "SELECT se.id, se.class_id, c.name, COALESCE(u.full_name, 'Chưa phân công'),
                    se.title, se.date,
                    COALESCE(SUM(CASE WHEN st.id IS NOT NULL AND a.present = 1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN st.id IS NOT NULL AND a.present = 0 AND a.leave_type = 'excused' THEN 1 ELSE 0 END), 0),
                    GROUP_CONCAT(CASE WHEN st.id IS NOT NULL AND a.present = 0 AND a.leave_type = 'excused' THEN st.name END, ', '),
                    COUNT(st.id),
                    se.cancelled,
                    se.cancel_reason
             FROM sessions se
             JOIN classes c ON c.id = se.class_id
             LEFT JOIN users u ON u.id = c.teacher_id AND u.active = 1
             LEFT JOIN students st ON st.class_id = c.id AND st.active = 1
             LEFT JOIN attendance a ON a.session_id = se.id AND a.student_id = st.id
             WHERE se.class_id = ?1 AND (?2 = '' OR substr(se.date, 1, 7) = ?2)
             GROUP BY se.id
             ORDER BY se.date ASC, se.id ASC",
        )
        .map_err(|_| err())?;
    let rows = st.query_map(params![cid, m], map_session_row).map_err(|_| err())?;
    Ok(Json(rows.filter_map(Result::ok).collect()))
}

/* Single-query list_calendar for 30+ classes (no N+1, supports class_id & teacher_id filters) */
async fn list_calendar(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<Vec<Session>>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    let m = clean_month(&q.month).unwrap_or_default();
    if !m.is_empty() { ensure_recurring_month(&conn, &m, q.class_id); }
    let filter_cid = q.class_id.unwrap_or(0);
    let filter_tid = if u.is_admin() { q.teacher_id.unwrap_or(0) } else { u.id };
    let mut st = conn
        .prepare(
            "SELECT se.id, se.class_id, c.name, COALESCE(u.full_name, 'Chưa phân công'),
                    se.title, se.date,
                    COALESCE(SUM(CASE WHEN st.id IS NOT NULL AND a.present = 1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN st.id IS NOT NULL AND a.present = 0 AND a.leave_type = 'excused' THEN 1 ELSE 0 END), 0),
                    GROUP_CONCAT(CASE WHEN st.id IS NOT NULL AND a.present = 0 AND a.leave_type = 'excused' THEN st.name END, ', '),
                    COUNT(st.id),
                    se.cancelled,
                    se.cancel_reason
             FROM sessions se
             JOIN classes c ON c.id = se.class_id
             LEFT JOIN users u ON u.id = c.teacher_id AND u.active = 1
             LEFT JOIN students st ON st.class_id = c.id AND st.active = 1
             LEFT JOIN attendance a ON a.session_id = se.id AND a.student_id = st.id
             WHERE c.active = 1
               AND (?1 = 1 OR c.teacher_id = ?2)
               AND (?3 = '' OR substr(se.date, 1, 7) = ?3)
               AND (?4 = 0 OR c.id = ?4)
               AND (?5 = 0 OR c.teacher_id = ?5)
             GROUP BY se.id
             ORDER BY se.date ASC, c.id ASC, se.id ASC",
        )
        .map_err(|_| err())?;
    let rows = st.query_map(params![u.is_admin() as i64, u.id, m, filter_cid, filter_tid], map_session_row).map_err(|_| err())?;
    Ok(Json(rows.filter_map(Result::ok).collect()))
}

async fn add_session(State(db): State<Db>, headers: HeaderMap, Json(input): Json<NewSession>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if input.title.trim().is_empty() || input.date.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Tên buổi và ngày là bắt buộc".into()));
    }
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    check_class(&conn, &u, input.class_id)?;
    conn.execute("INSERT INTO sessions(class_id,title,date,cancelled,cancel_reason) VALUES(?1,?2,?3,0,'')", params![input.class_id, input.title.trim(), input.date.trim()]).map_err(|_| err())?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT OR IGNORE INTO attendance(student_id,session_id,present,leave_type,note) SELECT id,?1,0,'unexcused','' FROM students WHERE active=1 AND class_id=?2",
        params![id, input.class_id],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "id": id, "ok": true })))
}


fn days_in_month_ym(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) { 29 } else { 28 }
        }
        _ => 30,
    }
}

/* Monday=0, Tuesday=1, ..., Sunday=6 */
fn monday_weekday(year: i32, month: u32, day: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    let m = month as i32;
    if m < 3 { y -= 1; }
    let dow = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + (day as i32)).rem_euclid(7);
    ((dow + 6) % 7) as u32
}

fn parse_ym(ym: &str) -> Option<(i32, u32)> {
    let s = ym.trim();
    if s.len() != 7 || s.as_bytes()[4] != b'-' { return None; }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u32 = s[5..7].parse().ok()?;
    if !(1..=12).contains(&m) { return None; }
    Some((y, m))
}

/* Parse "T3, T5, T7 · 17:00-19:00" -> ("1,3,5", "17:00-19:00") */
fn parse_weekdays_from_schedule(schedule: &str) -> (String, String) {
    let mut parts = schedule.split('·');
    let day_part = parts.next().unwrap_or("").trim();
    let time_part = parts.collect::<Vec<_>>().join("·").trim().to_string();
    let mut wds: BTreeSet<u32> = BTreeSet::new();
    for raw in day_part.split(|c: char| c == ',' || c == ';' || c == '/' || c.is_whitespace()) {
        let tok = raw.trim().to_uppercase();
        let idx = match tok.as_str() {
            "T2" => Some(0),
            "T3" => Some(1),
            "T4" => Some(2),
            "T5" => Some(3),
            "T6" => Some(4),
            "T7" => Some(5),
            "CN" => Some(6),
            _ => None,
        };
        if let Some(i) = idx { wds.insert(i); }
    }
    let wd_str = wds.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    (wd_str, time_part)
}

fn parse_wd_set(wd_str: &str) -> BTreeSet<u32> {
    wd_str
        .split(',')
        .filter_map(|s| s.trim().parse::<u32>().ok())
        .filter(|&d| d <= 6)
        .collect()
}

/* Auto-populate recurring monthly sessions for active classes when entering a new month */
fn ensure_recurring_month(conn: &Connection, month: &str, only_class: Option<i64>) {
    let Some((y, m)) = parse_ym(month) else { return; };
    let total_days = days_in_month_ym(y, m);
    let targets: Vec<(i64, String, String, String)> = {
        let sql = if only_class.is_some() {
            "SELECT id, schedule, weekdays, time_slot FROM classes WHERE active=1 AND id=?1"
        } else {
            "SELECT id, schedule, weekdays, time_slot FROM classes WHERE active=1"
        };
        let Ok(mut stmt) = conn.prepare(sql) else { return; };
        let res = if let Some(cid) = only_class {
            stmt.query_map([cid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .ok()
                .map(|it| it.filter_map(Result::ok).collect())
                .unwrap_or_default()
        } else {
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .ok()
                .map(|it| it.filter_map(Result::ok).collect())
                .unwrap_or_default()
        };
        res
    };

    for (cid, schedule, raw_wd, raw_time) in targets {
        let already_init: i64 = conn
            .query_row("SELECT COUNT(*) FROM class_months WHERE class_id=?1 AND month=?2", params![cid, month], |r| r.get(0))
            .unwrap_or(0);
        if already_init > 0 { continue; }

        let existing_ses: i64 = conn
            .query_row("SELECT COUNT(*) FROM sessions WHERE class_id=?1 AND substr(date,1,7)=?2", params![cid, month], |r| r.get(0))
            .unwrap_or(0);
        if existing_ses > 0 {
            let _ = conn.execute("INSERT OR IGNORE INTO class_months(class_id,month) VALUES(?1,?2)", params![cid, month]);
            continue;
        }

        let (parsed_wd, parsed_time) = parse_weekdays_from_schedule(&schedule);
        let wd_source = if !raw_wd.trim().is_empty() { raw_wd } else { parsed_wd };
        let time_source = if !raw_time.trim().is_empty() { raw_time } else { parsed_time };
        let wd_set = parse_wd_set(&wd_source);
        if wd_set.is_empty() {
            continue;
        }

        // Persist inferred recurring pattern so future edits stay fast
        let _ = conn.execute(
            "UPDATE classes SET weekdays=CASE WHEN weekdays='' THEN ?1 ELSE weekdays END,
                                 time_slot=CASE WHEN time_slot='' THEN ?2 ELSE time_slot END
             WHERE id=?3",
            params![wd_source, time_source, cid],
        );

        for day in 1..=total_days {
            let wd = monday_weekday(y, m, day);
            if wd_set.contains(&wd) {
                let d_str = format!("{y:04}-{m:02}-{day:02}");
                let title = format_date_title(&d_str, &time_source);
                if conn.execute(
                    "INSERT INTO sessions(class_id,title,date,cancelled,cancel_reason) VALUES(?1,?2,?3,0,'')",
                    params![cid, title, d_str],
                ).is_ok() {
                    let sid = conn.last_insert_rowid();
                    let _ = conn.execute(
                        "INSERT OR IGNORE INTO attendance(student_id,session_id,present,leave_type,note)
                         SELECT id,?1,0,'unexcused','' FROM students WHERE active=1 AND class_id=?2",
                        params![sid, cid],
                    );
                }
            }
        }
        let _ = conn.execute("INSERT OR IGNORE INTO class_months(class_id,month) VALUES(?1,?2)", params![cid, month]);
    }
}

fn format_date_title(date: &str, time_note: &str) -> String {
    let p: Vec<&str> = date.split('-').collect();
    let base = if p.len() == 3 { format!("Buổi {}/{}", p[2], p[1]) } else { format!("Buổi {date}") };
    if time_note.trim().is_empty() { base } else { format!("{base} · {}", time_note.trim()) }
}

async fn batch_sessions(State(db): State<Db>, headers: HeaderMap, Json(input): Json<BatchScheduleInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let month = input.month.trim();
    if month.len() != 7 || month.as_bytes()[4] != b'-' {
        return Err((StatusCode::BAD_REQUEST, "Tháng không hợp lệ".into()));
    }
    let prefix = format!("{month}-");
    let valid_dates: BTreeSet<String> = input
        .dates
        .into_iter()
        .map(|d| d.trim().to_string())
        .filter(|d| d.len() == 10 && d.starts_with(&prefix))
        .collect();

    let mut conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    check_class(&conn, &u, input.class_id)?;
    let tx = conn.transaction().map_err(|_| err())?;

    if input.sync_removed {
        let existing: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id,date FROM sessions WHERE class_id=?1 AND substr(date,1,7)=?2").map_err(|_| err())?;
            let rows = stmt.query_map(params![input.class_id, month], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|_| err())?;
            rows.filter_map(Result::ok).collect()
        };
        for (sid, sdate) in existing {
            if !valid_dates.contains(&sdate) {
                tx.execute("DELETE FROM attendance WHERE session_id=?1", [sid]).map_err(|_| err())?;
                tx.execute("DELETE FROM sessions WHERE id=?1", [sid]).map_err(|_| err())?;
            }
        }
    }

    let mut created = 0i64;
    for d in &valid_dates {
        let exists: i64 = tx.query_row("SELECT COUNT(*) FROM sessions WHERE class_id=?1 AND date=?2", params![input.class_id, d], |r| r.get(0)).map_err(|_| err())?;
        if exists == 0 {
            let title = format_date_title(d, &input.time_note);
            tx.execute("INSERT INTO sessions(class_id,title,date,cancelled,cancel_reason) VALUES(?1,?2,?3,0,'')", params![input.class_id, title, d]).map_err(|_| err())?;
            let sid = tx.last_insert_rowid();
            tx.execute(
                "INSERT OR IGNORE INTO attendance(student_id,session_id,present,leave_type,note) SELECT id,?1,0,'unexcused','' FROM students WHERE active=1 AND class_id=?2",
                params![sid, input.class_id],
            ).map_err(|_| err())?;
            created += 1;
        }
    }
    tx.execute("INSERT OR IGNORE INTO class_months(class_id,month) VALUES(?1,?2)", params![input.class_id, month]).map_err(|_| err())?;
    tx.commit().map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true, "total": valid_dates.len(), "created": created })))
}

async fn delete_session(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM sessions WHERE id=?1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy buổi học".into()))?;
    check_class(&conn, &u, cid)?;
    conn.execute("DELETE FROM attendance WHERE session_id=?1", [id]).map_err(|_| err())?;
    conn.execute("DELETE FROM sessions WHERE id=?1", [id]).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn cancel_session(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>, Json(input): Json<CancelSessionInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM sessions WHERE id=?1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy buổi học".into()))?;
    check_class(&conn, &u, cid)?;
    if input.cancelled {
        let reason = if input.reason.trim().is_empty() { "Nghỉ đột xuất" } else { input.reason.trim() };
        conn.execute("UPDATE sessions SET cancelled=1, cancel_reason=?1 WHERE id=?2", params![reason, id]).map_err(|_| err())?;
        conn.execute("UPDATE attendance SET present=0, leave_type='unexcused' WHERE session_id=?1", [id]).map_err(|_| err())?;
    } else {
        conn.execute("UPDATE sessions SET cancelled=0, cancel_reason='' WHERE id=?1", [id]).map_err(|_| err())?;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn roster(State(db): State<Db>, headers: HeaderMap, Path(id): Path<i64>) -> Result<Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let cid: i64 = conn.query_row("SELECT class_id FROM sessions WHERE id=?1", [id], |r| r.get(0)).map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy buổi học".into()))?;
    check_class(&conn, &u, cid)?;
    let mut st = conn
        .prepare(
            "SELECT s.id, s.name, s.phone, COALESCE(a.present, 0), COALESCE(a.leave_type, 'unexcused'), COALESCE(a.note, ''), s.study_status
             FROM students s
             LEFT JOIN attendance a ON a.student_id = s.id AND a.session_id = ?1
             WHERE s.class_id = ?2 AND s.active = 1
             ORDER BY s.name COLLATE NOCASE",
        )
        .map_err(|_| err())?;
    let rows = st
        .query_map(params![id, cid], |r| {
            let pres: i64 = r.get(3)?;
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "name": r.get::<_, String>(1)?,
                "phone": r.get::<_, String>(2)?,
                "present": pres == 1,
                "leave_type": r.get::<_, String>(4)?,
                "note": r.get::<_, String>(5)?,
                "study_status": r.get::<_, String>(6)?,
            }))
        })
        .map_err(|_| err())?;
    Ok(Json(rows.filter_map(Result::ok).collect()))
}

async fn mark_attendance(State(db): State<Db>, headers: HeaderMap, Path((sid, student_id)): Path<(i64, i64)>, Json(input): Json<Mark>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let (cid, cancelled): (i64, i64) = conn
        .query_row("SELECT class_id, cancelled FROM sessions WHERE id=?1", [sid], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy buổi học".into()))?;
    check_class(&conn, &u, cid)?;
    if cancelled == 1 {
        return Err((StatusCode::BAD_REQUEST, "Buổi học này đang báo Nghỉ đột xuất. Hãy khôi phục buổi học trước khi điểm danh.".into()));
    }
    let same_class: i64 = conn
        .query_row("SELECT COUNT(*) FROM students WHERE id=?1 AND class_id=?2 AND active=1", params![student_id, cid], |r| r.get(0))
        .unwrap_or(0);
    if same_class == 0 {
        return Err((StatusCode::BAD_REQUEST, "Học sinh không thuộc lớp học của buổi này".into()));
    }
    let lt = if input.present { "present" } else if input.leave_type == "excused" { "excused" } else { "unexcused" };
    conn.execute(
        "INSERT INTO attendance(student_id,session_id,present,leave_type,note) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(student_id,session_id) DO UPDATE SET present=excluded.present, leave_type=excluded.leave_type, note=excluded.note",
        params![student_id, sid, input.present as i64, lt, input.note.trim()],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

async fn mark_all(State(db): State<Db>, headers: HeaderMap, Path(sid): Path<i64>, Json(input): Json<Mark>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let (cid, cancelled): (i64, i64) = conn
        .query_row("SELECT class_id, cancelled FROM sessions WHERE id=?1", [sid], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy buổi học".into()))?;
    check_class(&conn, &u, cid)?;
    if cancelled == 1 {
        return Err((StatusCode::BAD_REQUEST, "Buổi học này đang báo Nghỉ đột xuất. Hãy khôi phục buổi học trước khi điểm danh.".into()));
    }
    let lt = if input.present { "present" } else { "unexcused" };
    conn.execute(
        "INSERT INTO attendance(student_id,session_id,present,leave_type,note)
         SELECT id, ?1, ?2, ?3, '' FROM students WHERE class_id=?4 AND active=1
         ON CONFLICT(student_id,session_id) DO UPDATE SET present=excluded.present, leave_type=excluded.leave_type",
        params![sid, input.present as i64, lt, cid],
    ).map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/* Accurate per-class report excluding cancelled sessions & defaulting unmarked sessions to absent */
fn report_for(conn: &Connection, cid: i64, m: &str) -> Result<(i64, i64, Vec<Report>), (StatusCode, String)> {
    let total_sessions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE class_id=?1 AND cancelled=0 AND (?2='' OR substr(date,1,7)=?2)",
            params![cid, m],
            |r| r.get(0),
        )
        .map_err(|_| err())?;
    let cancelled_sessions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE class_id=?1 AND cancelled=1 AND (?2='' OR substr(date,1,7)=?2)",
            params![cid, m],
            |r| r.get(0),
        )
        .map_err(|_| err())?;

    let mut st = conn
        .prepare(
            "SELECT s.id, c.name, s.name, s.phone, s.study_status, s.rate,
                    COALESCE(SUM(CASE WHEN se.id IS NOT NULL AND a.present = 1 THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN se.id IS NOT NULL AND a.present = 0 AND a.leave_type = 'excused' THEN 1 ELSE 0 END), 0)
             FROM students s
             JOIN classes c ON c.id = s.class_id
             LEFT JOIN attendance a ON a.student_id = s.id
             LEFT JOIN sessions se ON se.id = a.session_id AND se.class_id = s.class_id AND se.cancelled = 0 AND (?2 = '' OR substr(se.date, 1, 7) = ?2)
             WHERE s.class_id = ?1 AND s.active = 1
             GROUP BY s.id
             ORDER BY s.name COLLATE NOCASE",
        )
        .map_err(|_| err())?;
    let rows = st
        .query_map(params![cid, m], |r| {
            let rate: i64 = r.get(5)?;
            let present: i64 = r.get(6)?;
            let excused: i64 = r.get(7)?;
            let absent = (total_sessions - present - excused).max(0);
            Ok(Report {
                id: r.get(0)?,
                class_name: r.get(1)?,
                name: r.get(2)?,
                phone: r.get(3)?,
                study_status: r.get(4)?,
                rate,
                sessions: present,
                excused,
                absent,
                total_sessions,
                cancelled_sessions,
                total: present * rate,
            })
        })
        .map_err(|_| err())?;
    Ok((total_sessions, cancelled_sessions, rows.filter_map(Result::ok).collect()))
}

async fn reports(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<Vec<Report>>, (StatusCode, String)> {
    let cid = q.class_id.ok_or((StatusCode::BAD_REQUEST, "Thiếu class_id".into()))?;
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    check_class(&conn, &u, cid)?;
    let (_, _, rows) = report_for(&conn, cid, &clean_month(&q.month).unwrap_or_default())?;
    Ok(Json(rows))
}

async fn summary(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<Summary>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    let m = clean_month(&q.month).unwrap_or_default();
    let classes: i64 = conn
        .query_row("SELECT COUNT(*) FROM classes WHERE active=1 AND (?1=1 OR teacher_id=?2)", params![u.is_admin() as i64, u.id], |r| r.get(0))
        .unwrap_or(0);

    let Some(cid) = q.class_id else {
        return Ok(Json(Summary { classes, students: 0, sessions: 0, cancelled_sessions: 0, attendance: 0, revenue: 0 }));
    };
    check_class(&conn, &u, cid)?;
    let (sessions, cancelled_sessions, reps) = report_for(&conn, cid, &m)?;
    let students = reps.len() as i64;
    let attendance: i64 = reps.iter().map(|r| r.sessions).sum();
    let revenue: i64 = reps.iter().map(|r| r.total).sum();
    Ok(Json(Summary { classes, students, sessions, cancelled_sessions, attendance, revenue }))
}

fn build_overview_conn(conn: &Connection, u: &AuthUser, m: &str) -> Result<OverviewReport, (StatusCode, String)> {
    let class_list: Vec<(i64, String, String, String)> = {
        let mut st = conn
            .prepare(
                "SELECT c.id, c.name, c.schedule, COALESCE(u.full_name, 'Chưa phân công')
                 FROM classes c
                 LEFT JOIN users u ON u.id = c.teacher_id AND u.active = 1
                 WHERE c.active = 1 AND (?1 = 1 OR c.teacher_id = ?2)
                 ORDER BY c.id ASC",
            )
            .map_err(|_| err())?;
        let rows = st.query_map(params![u.is_admin() as i64, u.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(|_| err())?;
        rows.filter_map(Result::ok).collect()
    };

    let mut by_class = Vec::new();
    let mut by_student: Vec<StudentTotalReport> = Vec::new();
    let mut grand_present = 0i64;
    let mut grand_excused = 0i64;
    let mut grand_absent = 0i64;
    let mut grand_total = 0i64;

    for (cid, cname, schedule, teacher_name) in class_list {
        let (total_sessions, cancelled_sessions, rows) = report_for(conn, cid, m)?;
        let class_present: i64 = rows.iter().map(|r| r.sessions).sum();
        let class_excused: i64 = rows.iter().map(|r| r.excused).sum();
        let class_absent: i64 = rows.iter().map(|r| r.absent).sum();
        let class_total: i64 = rows.iter().map(|r| r.total).sum();

        grand_present += class_present;
        grand_excused += class_excused;
        grand_absent += class_absent;
        grand_total += class_total;

        for r in &rows {
            let norm_name = r.name.trim().to_lowercase();
            let norm_phone = r.phone.trim();
            let found_idx = by_student.iter().position(|st| {
                if st.name.trim().to_lowercase() != norm_name { return false; }
                let sp = st.phone.trim();
                sp.is_empty() || norm_phone.is_empty() || sp == norm_phone
            });
            let bd = StudentClassBreakdown {
                class_name: cname.clone(),
                sessions: r.sessions,
                excused: r.excused,
                absent: r.absent,
                rate: r.rate,
                total: r.total,
            };
            if let Some(idx) = found_idx {
                let entry = &mut by_student[idx];
                if entry.phone.trim().is_empty() && !norm_phone.is_empty() {
                    entry.phone = norm_phone.to_string();
                }
                entry.class_count += 1;
                entry.present_sessions += r.sessions;
                entry.excused_sessions += r.excused;
                entry.absent_sessions += r.absent;
                entry.total_tuition += r.total;
                entry.breakdown.push(bd);
            } else {
                by_student.push(StudentTotalReport {
                    name: r.name.clone(),
                    phone: r.phone.clone(),
                    class_count: 1,
                    present_sessions: r.sessions,
                    excused_sessions: r.excused,
                    absent_sessions: r.absent,
                    total_tuition: r.total,
                    breakdown: vec![bd],
                });
            }
        }

        by_class.push(ClassReportGroup {
            class_id: cid,
            class_name: cname,
            teacher_name,
            schedule,
            total_sessions,
            cancelled_sessions,
            students: rows,
            class_present,
            class_excused,
            class_absent,
            class_total,
        });
    }

    by_student.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(OverviewReport { by_class, by_student, grand_present, grand_excused, grand_absent, grand_total })
}

async fn overview(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Json<OverviewReport>, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    let m = clean_month(&q.month).unwrap_or_default();
    Ok(Json(build_overview_conn(&conn, &u, &m)?))
}

async fn export_csv(State(db): State<Db>, headers: HeaderMap, Query(q): Query<ClassQuery>) -> Result<Response, (StatusCode, String)> {
    let conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &q.token)?;
    let m_opt = clean_month(&q.month);
    let m = m_opt.clone().unwrap_or_default();
    let period_vn = format_period_vn(&m_opt);
    let mut csv = String::new();

    if let Some(cid) = q.class_id {
        check_class(&conn, &u, cid)?;
        let (cname, csched, tname): (String, String, String) = conn
            .query_row("SELECT c.name, c.schedule, COALESCE(u.full_name, '') FROM classes c LEFT JOIN users u ON u.id = c.teacher_id WHERE c.id = ?1", [cid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap_or_else(|_| (format!("Lớp #{cid}"), String::new(), String::new()));
        let (total_ses, cancelled_ses, rows) = report_for(&conn, cid, &m)?;
        let sum_pres: i64 = rows.iter().map(|r| r.sessions).sum();
        let sum_exc: i64 = rows.iter().map(|r| r.excused).sum();
        let sum_abs: i64 = rows.iter().map(|r| r.absent).sum();
        let sum_money: i64 = rows.iter().map(|r| r.total).sum();

        csv.push_str(&format!(
            "\"BÁO CÁO HỌC PHÍ LỚP: {}\",\"Giáo viên: {}\",\"Kỳ báo cáo: {}\",\"Lịch: {}\",\"Buổi nghỉ đột xuất: {}\"\n\n",
            csv_esc(&cname), csv_esc(&tname), csv_esc(&period_vn), csv_esc(&csched), cancelled_ses
        ));
        csv.push_str("\"STT\",\"Họ và tên học sinh\",\"Số điện thoại\",\"Trạng thái\",\"Tổng buổi dạy\",\"Có mặt\",\"Nghỉ có phép\",\"Nghỉ (không phép/mặc định)\",\"Đơn giá / buổi (VNĐ)\",\"Tổng tiền học phí (VNĐ)\"\n");
        for (idx, r) in rows.iter().enumerate() {
            let st_vn = match r.study_status.as_str() { "paused" => "Tạm nghỉ", "quit" => "Đã nghỉ học", _ => "Đang học" };
            csv.push_str(&format!(
                "{},\"{}\",\"{}\",\"{}\",{},{},{},{},{},{}\n",
                idx + 1, csv_esc(&r.name), csv_esc(&r.phone), st_vn, r.total_sessions, r.sessions, r.excused, r.absent, r.rate, r.total
            ));
        }
        csv.push_str(&format!(
            "\"\",\"TỔNG CỘNG LỚP {}\",\"\",\"\",{},{},{},{},\"\",{}\n",
            csv_esc(&cname), total_ses, sum_pres, sum_exc, sum_abs, sum_money
        ));
        let filename = match m_opt {
            Some(ms) => format!("attachment; filename=bao-cao-lop-{cid}-{ms}.csv"),
            None => format!("attachment; filename=bao-cao-lop-{cid}.csv"),
        };
        return Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (header::CONTENT_DISPOSITION, filename)], format!("\u{feff}{csv}")).into_response());
    }

    let ov = build_overview_conn(&conn, &u, &m)?;
    csv.push_str(&format!("\"BÁO CÁO HỌC PHÍ THEO TỪNG LỚP & TỔNG HỢP TỪNG HỌC SINH\",\"Kỳ báo cáo: {}\"\n\n", csv_esc(&period_vn)));
    csv.push_str("\"PHẦN 1: BÁO CÁO CHI TIẾT THEO TỪNG LỚP\"\n");
    for grp in &ov.by_class {
        csv.push_str(&format!(
            "\n\"LỚP: {}\",\"Giáo viên: {}\",\"Lịch: {}\",\"Buổi thực dạy: {}\",\"Buổi nghỉ đột xuất: {}\"\n",
            csv_esc(&grp.class_name), csv_esc(&grp.teacher_name), csv_esc(&grp.schedule), grp.total_sessions, grp.cancelled_sessions
        ));
        csv.push_str("\"STT\",\"Họ và tên học sinh\",\"Số điện thoại\",\"Trạng thái\",\"Tổng buổi dạy\",\"Có mặt\",\"Nghỉ có phép\",\"Nghỉ\",\"Đơn giá / buổi (VNĐ)\",\"Tổng tiền học phí (VNĐ)\"\n");
        for (idx, r) in grp.students.iter().enumerate() {
            let st_vn = match r.study_status.as_str() { "paused" => "Tạm nghỉ", "quit" => "Đã nghỉ học", _ => "Đang học" };
            csv.push_str(&format!(
                "{},\"{}\",\"{}\",\"{}\",{},{},{},{},{},{}\n",
                idx + 1, csv_esc(&r.name), csv_esc(&r.phone), st_vn, r.total_sessions, r.sessions, r.excused, r.absent, r.rate, r.total
            ));
        }
        csv.push_str(&format!(
            "\"\",\"TỔNG CỘNG LỚP {}\",\"\",\"\",{},{},{},{},\"\",{}\n",
            csv_esc(&grp.class_name), grp.total_sessions, grp.class_present, grp.class_excused, grp.class_absent, grp.class_total
        ));
    }

    csv.push_str("\n\"PHẦN 2: TỔNG HỢP TỔNG TIỀN HỌC PHÍ CỦA TỪNG HỌC SINH (GỘP CÁC LỚP)\"\n");
    csv.push_str("\"STT\",\"Họ và tên học sinh\",\"Số điện thoại\",\"Số lớp theo học\",\"Chi tiết từng lớp\",\"Tổng có mặt\",\"Nghỉ có phép\",\"Nghỉ\",\"TỔNG TIỀN HỌC PHÍ (VNĐ)\"\n");
    for (idx, st) in ov.by_student.iter().enumerate() {
        let detail: Vec<String> = st.breakdown.iter().map(|b| format!("{}: {} buổi ({}đ)", b.class_name, b.sessions, b.total)).collect();
        csv.push_str(&format!(
            "{},\"{}\",\"{}\",{},\"{}\",{},{},{},{}\n",
            idx + 1, csv_esc(&st.name), csv_esc(&st.phone), st.class_count, csv_esc(&detail.join("; ")),
            st.present_sessions, st.excused_sessions, st.absent_sessions, st.total_tuition
        ));
    }
    csv.push_str(&format!(
        "\"\",\"TỔNG CỘNG TOÀN BỘ HỌC PHÍ\",\"\",\"\",\"\",{},{},{},{}\n",
        ov.grand_present, ov.grand_excused, ov.grand_absent, ov.grand_total
    ));

    let filename = match m_opt {
        Some(ms) => format!("attachment; filename=bao-cao-tat-ca-lop-{ms}.csv"),
        None => String::from("attachment; filename=bao-cao-tat-ca-lop.csv"),
    };
    Ok(([(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (header::CONTENT_DISPOSITION, filename)], format!("\u{feff}{csv}")).into_response())
}


async fn copy_month_sessions(State(db): State<Db>, headers: HeaderMap, Json(input): Json<CopyMonthInput>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some((fy, fm)) = parse_ym(&input.from_month) else {
        return Err((StatusCode::BAD_REQUEST, "Tháng nguồn không hợp lệ".into()));
    };
    let Some((ty, tm)) = parse_ym(&input.to_month) else {
        return Err((StatusCode::BAD_REQUEST, "Tháng đích không hợp lệ".into()));
    };
    let from_m = format!("{fy:04}-{fm:02}");
    let to_m = format!("{ty:04}-{tm:02}");
    if from_m == to_m {
        return Err((StatusCode::BAD_REQUEST, "Tháng nguồn và tháng đích phải khác nhau".into()));
    }
    let to_days = days_in_month_ym(ty, tm);

    let mut conn = db.lock().map_err(|_| err())?;
    let u = authenticate(&conn, &headers, &None)?;
    let target_classes: Vec<(i64, String, String, String)> = if let Some(cid) = input.class_id {
        check_class(&conn, &u, cid)?;
        let row = conn.query_row("SELECT id, schedule, weekdays, time_slot FROM classes WHERE id=?1 AND active=1", [cid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(|_| (StatusCode::NOT_FOUND, "Không tìm thấy lớp học".into()))?;
        vec![row]
    } else {
        let mut st = conn.prepare("SELECT id, schedule, weekdays, time_slot FROM classes WHERE active=1 AND (?1=1 OR teacher_id=?2) ORDER BY id").map_err(|_| err())?;
        let rows = st.query_map(params![u.is_admin() as i64, u.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map_err(|_| err())?;
        rows.filter_map(Result::ok).collect()
    };

    let tx = conn.transaction().map_err(|_| err())?;
    let mut created_total = 0i64;
    let mut updated_classes = 0i64;

    for (cid, schedule, raw_wd, raw_time) in target_classes {
        // Infer weekday set from sessions of from_month first; fallback to saved class weekdays
        let mut wd_set: BTreeSet<u32> = BTreeSet::new();
        {
            let mut st = tx.prepare("SELECT date FROM sessions WHERE class_id=?1 AND substr(date,1,7)=?2").map_err(|_| err())?;
            let dates = st.query_map(params![cid, from_m], |r| r.get::<_, String>(0)).map_err(|_| err())?;
            for ds in dates.filter_map(Result::ok) {
                if ds.len() == 10 {
                    if let Ok(day) = ds[8..10].parse::<u32>() {
                        wd_set.insert(monday_weekday(fy, fm, day));
                    }
                }
            }
        }
        let (parsed_wd, parsed_time) = parse_weekdays_from_schedule(&schedule);
        if wd_set.is_empty() {
            wd_set = parse_wd_set(if !raw_wd.trim().is_empty() { &raw_wd } else { &parsed_wd });
        }
        if wd_set.is_empty() { continue; }
        let time_note = if !raw_time.trim().is_empty() { raw_time } else { parsed_time };

        let mut class_created = 0i64;
        for day in 1..=to_days {
            if wd_set.contains(&monday_weekday(ty, tm, day)) {
                let d_str = format!("{ty:04}-{tm:02}-{day:02}");
                let exists: i64 = tx.query_row("SELECT COUNT(*) FROM sessions WHERE class_id=?1 AND date=?2", params![cid, d_str], |r| r.get(0)).map_err(|_| err())?;
                if exists == 0 {
                    let title = format_date_title(&d_str, &time_note);
                    tx.execute("INSERT INTO sessions(class_id,title,date,cancelled,cancel_reason) VALUES(?1,?2,?3,0,'')", params![cid, title, d_str]).map_err(|_| err())?;
                    let sid = tx.last_insert_rowid();
                    tx.execute(
                        "INSERT OR IGNORE INTO attendance(student_id,session_id,present,leave_type,note)
                         SELECT id,?1,0,'unexcused','' FROM students WHERE active=1 AND class_id=?2",
                        params![sid, cid],
                    ).map_err(|_| err())?;
                    class_created += 1;
                }
            }
        }
        let _ = tx.execute("INSERT OR IGNORE INTO class_months(class_id,month) VALUES(?1,?2)", params![cid, to_m]);
        created_total += class_created;
        updated_classes += 1;
    }

    tx.commit().map_err(|_| err())?;
    Ok(Json(serde_json::json!({ "ok": true, "created": created_total, "classes": updated_classes })))
}

#[tokio::main]
async fn main() {
    let db = Arc::new(Mutex::new(init_db()));
    let app = Router::new()
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/password", put(auth_change_pw))
        .route("/api/users", get(list_users).post(add_user))
        .route("/api/users/:id", put(update_user).delete(remove_user))
        .route("/api/staff.csv", get(export_staff))
        .route("/api/classes", get(list_classes).post(add_class))
        .route("/api/classes/:id", put(update_class).delete(delete_class))
        .route("/api/students", get(list_students).post(add_student))
        .route("/api/students/:id", put(update_student).delete(delete_student))
        .route("/api/students/:id/status", put(set_student_status))
        .route("/api/sessions", get(list_sessions).post(add_session))
        .route("/api/sessions/batch", post(batch_sessions))
        .route("/api/sessions/copy-month", post(copy_month_sessions))
        .route("/api/sessions/:id", delete(delete_session))
        .route("/api/sessions/:id/cancel", put(cancel_session))
        .route("/api/sessions/:id/roster", get(roster))
        .route("/api/sessions/:id/attendance-all", put(mark_all))
        .route("/api/sessions/:sid/attendance/:student_id", put(mark_attendance))
        .route("/api/calendar", get(list_calendar))
        .route("/api/reports", get(reports))
        .route("/api/reports/overview", get(overview))
        .route("/api/summary", get(summary))
        .route("/api/export.csv", get(export_csv))
        .nest_service("/", ServeDir::new("web"))
        .with_state(db);
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3000);
    let addr: SocketAddr = format!("{host}:{port}").parse().expect("HOST/PORT không hợp lệ");
    println!("Mở ứng dụng tại http://{addr}");
    axum::serve(tokio::net::TcpListener::bind(addr).await.unwrap(), app).await.unwrap();
}
