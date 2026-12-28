const $ = s => document.querySelector(s);
const DOW_LABELS = ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'];

function nowMonthStr() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
}
function todayStr() { return new Date().toLocaleDateString('sv-SE'); }
function addMonths(ym, delta) {
  const [y, m] = ym.split('-').map(Number);
  const d = new Date(y, m - 1 + delta, 1);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
}
function monthLabel(ym) {
  const [y, m] = ym.split('-');
  return `Tháng ${m}/${y}`;
}
function daysInMonth(ym) {
  const [y, m] = ym.split('-').map(Number);
  return new Date(y, m, 0).getDate();
}
function mondayIndex(y, m, day) { return (new Date(y, m - 1, day).getDay() + 6) % 7; }
function pad2(n) { return String(n).padStart(2, '0'); }

const state = {
  token: localStorage.getItem('lopnho_token') || '',
  user: null,
  users: [],
  classes: [],
  currentClassId: Number(localStorage.getItem('lopnho_class_id')) || null,
  currentMonth: localStorage.getItem('lopnho_month') || nowMonthStr(),
  calClassFilter: '',
  calTeacherFilter: '',
  reportAllMonths: false,
  reportMode: 'all',
  students: [],
  sessions: [],
  calendarSessions: [],
  reports: [],
  overviewReport: { by_class: [], by_student: [], grand_present: 0, grand_absent: 0, grand_total: 0 },
  summary: {}
};

const pickers = {
  class: { month: state.currentMonth, selected: new Set(), marked: new Set(), touchedMonths: new Set() },
  sched: { month: state.currentMonth, selected: new Set(), marked: new Set(), touchedMonths: new Set() }
};
let singlePickerMonth = state.currentMonth;
let singleSelectedDate = todayStr();

const isAdmin = () => state.user?.role === 'admin';
const money = n => new Intl.NumberFormat('vi-VN').format(n || 0) + ' ₫';
const initials = n => (n || '?').trim().split(/\s+/).slice(-2).map(x => x[0] || '').join('').toUpperCase() || '?';
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

async function api(path, opts = {}) {
  const headers = { 'Content-Type': 'application/json', ...(opts.headers || {}) };
  if (state.token) headers['Authorization'] = 'Bearer ' + state.token;
  const r = await fetch('/api/' + path, { ...opts, headers });
  if (r.status === 401 && !path.startsWith('auth/login')) {
    state.token = '';
    state.user = null;
    localStorage.removeItem('lopnho_token');
    showAuthScreen();
    throw Error('Vui lòng đăng nhập để tiếp tục.');
  }
  if (!r.ok) throw Error(await r.text());
  return r.json();
}

function currentClass() {
  return state.classes.find(c => c.id === state.currentClassId) || null;
}

function findSessionById(id) {
  return state.calendarSessions.find(s => s.id === id) || state.sessions.find(s => s.id === id) || null;
}

function empty(msg, actionHtml = '') {
  return `<div class="empty"><div class="empty-illustration">✳</div><div>${msg}</div>${actionHtml ? `<div style="margin-top:12px">${actionHtml}</div>` : ''}</div>`;
}

function dateParts(d) {
  const x = new Date(d + 'T12:00:00');
  return {
    day: x.toLocaleDateString('vi-VN', { day: '2-digit' }),
    month: x.toLocaleDateString('vi-VN', { month: 'short' }).replace('.', '').toUpperCase(),
    full: x.toLocaleDateString('vi-VN', { weekday: 'short', day: '2-digit', month: '2-digit', year: 'numeric' })
  };
}

/* Floating Toast System (Top-Layer Popover) */
function promoteToastLayer() {
  const stack = $('#toast-stack');
  if (!stack || typeof stack.showPopover !== 'function') return;
  try {
    if (stack.matches(':popover-open')) stack.hidePopover();
    if (stack.children.length > 0) stack.showPopover();
  } catch {}
}

function dismissToast(card) {
  if (!card || card.classList.contains('leaving')) return;
  card.classList.add('leaving');
  setTimeout(() => {
    card.remove();
    const stack = $('#toast-stack');
    if (stack && !stack.children.length && typeof stack.hidePopover === 'function') {
      try { stack.hidePopover(); } catch {}
    }
  }, 190);
}

function toast(msg, type = 'success', customTitle = '') {
  const stack = $('#toast-stack');
  if (!stack) return;
  const meta = {
    success: { icon: '✓', title: 'Thành công' },
    error: { icon: '!', title: 'Không thể thực hiện' },
    warning: { icon: '!', title: 'Vui lòng kiểm tra' },
    info: { icon: '✦', title: 'Thông báo' }
  }[type] || { icon: '✦', title: 'Thông báo' };

  const card = document.createElement('div');
  card.className = `toast-card ${type}`;
  card.innerHTML = `
    <div class="toast-badge">${meta.icon}</div>
    <div class="toast-content">
      <b class="toast-title">${esc(customTitle || meta.title)}</b>
      <span class="toast-msg">${esc(msg)}</span>
    </div>
    <button type="button" class="toast-close" aria-label="Đóng">×</button>
    <div class="toast-bar"></div>
  `;
  card.querySelector('.toast-close').onclick = () => dismissToast(card);
  if (stack.children.length >= 4) dismissToast(stack.firstElementChild);
  stack.appendChild(card);
  promoteToastLayer();
  setTimeout(() => dismissToast(card), 3400);
}

function flagInvalid(input, msg) {
  if (input) {
    input.classList.remove('input-error');
    void input.offsetWidth;
    input.classList.add('input-error');
    input.focus();
    input.addEventListener('input', () => input.classList.remove('input-error'), { once: true });
  }
  toast(msg, 'warning');
}

function askConfirm({ title = 'Xác nhận thao tác', message = '', confirmText = 'Xác nhận xóa' }) {
  return new Promise(resolve => {
    const dlg = $('#confirm-dialog');
    const okBtn = $('#confirm-ok-btn');
    const cancelBtn = $('#confirm-cancel-btn');
    $('#confirm-title').textContent = title;
    $('#confirm-message').textContent = message;
    okBtn.textContent = confirmText;

    let settled = false;
    const finish = result => {
      if (settled) return;
      settled = true;
      dlg.removeEventListener('close', onClose);
      dlg.removeEventListener('click', onBackdrop);
      if (dlg.open) dlg.close();
      resolve(result);
    };
    const onClose = () => finish(false);
    const onBackdrop = e => { if (e.target === dlg) finish(false); };

    okBtn.onclick = () => finish(true);
    cancelBtn.onclick = () => finish(false);
    dlg.addEventListener('close', onClose);
    dlg.addEventListener('click', onBackdrop);
    dlg.showModal();
    promoteToastLayer();
  });
}

/* Auth Screen & Login / Logout */
function showAuthScreen() {
  $('#app-shell').style.display = 'none';
  $('#auth-screen').style.display = 'grid';
}

function showAppShell() {
  $('#auth-screen').style.display = 'none';
  $('#app-shell').style.display = 'block';
  const u = state.user;
  if (!u) return;
  const admin = isAdmin();
  $('#sidebar-avatar').textContent = initials(u.full_name);
  $('#sidebar-user-name').textContent = u.full_name;
  $('#sidebar-user-role').textContent = admin ? 'Quản trị viên (Admin)' : `Giáo viên (@${u.username})`;
  $('#brand-role-tag').textContent = admin ? 'QUẢN TRỊ HỆ THỐNG' : 'KHÔNG GIAN GIÁO VIÊN';
  const chip = $('#topbar-role-chip');
  chip.textContent = admin ? 'ADMIN' : 'GIÁO VIÊN';
  chip.classList.toggle('admin', admin);
  $('#nav-users-btn').style.display = admin ? 'flex' : 'none';
  $('#overview-welcome').innerHTML = `Xin chào, ${esc(u.full_name)} <span class="wave">✳</span>`;
  if (!admin && $('#page-users').classList.contains('active')) {
    navigate('overview');
  }
}

$('#login-form').onsubmit = async e => {
  e.preventDefault();
  const f = e.currentTarget;
  const username = f.elements.username.value.trim();
  const password = f.elements.password.value;
  if (!username) { flagInvalid(f.elements.username, 'Vui lòng nhập tên đăng nhập.'); return; }
  if (!password) { flagInvalid(f.elements.password, 'Vui lòng nhập mật khẩu.'); return; }
  try {
    const res = await api('auth/login', {
      method: 'POST',
      body: JSON.stringify({ username, password })
    });
    state.token = res.token;
    state.user = res.user;
    state.calClassFilter = '';
    state.calTeacherFilter = '';
    localStorage.setItem('lopnho_token', res.token);
    f.reset();
    showAppShell();
    toast(`Xin chào ${res.user.full_name}!`, 'success', 'Đăng nhập thành công');
    await refresh();
  } catch (err) {
    toast(err.message || 'Đăng nhập không thành công.', 'error');
  }
};

async function doLogout() {
  try { await api('auth/logout', { method: 'POST' }); } catch {}
  state.token = '';
  state.user = null;
  localStorage.removeItem('lopnho_token');
  showAuthScreen();
  toast('Bạn đã đăng xuất khỏi hệ thống.', 'info');
}
function setReportMode(mode) {
  state.reportMode = mode;
  document.querySelectorAll('.rtab').forEach(b => b.classList.toggle('active', b.dataset.rmode === mode));
  $('#reports-overview-wrap').style.display = mode === 'all' ? 'block' : 'none';
  $('#reports-single-wrap').style.display = mode === 'single' ? 'block' : 'none';
}

function setCalendarClassFilter(val) {
  state.calClassFilter = val;
  renderMonthBoard();
  renderSessions();
}

function setCalendarTeacherFilter(val) {
  state.calTeacherFilter = val;
  renderMonthBoard();
  renderSessions();
}

function filteredCalendarSessions() {
  return state.calendarSessions.filter(s => {
    if (state.calClassFilter && String(s.class_id) !== String(state.calClassFilter)) return false;
    if (state.calTeacherFilter) {
      const cls = state.classes.find(c => c.id === s.class_id);
      if (!cls || String(cls.teacher_id) !== String(state.calTeacherFilter)) return false;
    }
    return true;
  });
}

function autofillStudentPhone(val) {
  const form = $('#student-form');
  if (!form || form.dataset.editId) return;
  const found = (state.overviewReport?.by_student || []).find(
    s => s.name.trim().toLowerCase() === String(val || '').trim().toLowerCase()
  );
  if (found && found.phone && !form.elements.phone.value.trim()) {
    form.elements.phone.value = found.phone;
  }
}

function classExportUrl(classId) {
  const tok = encodeURIComponent(state.token);
  return state.reportAllMonths
    ? `/api/export.csv?class_id=${classId}&token=${tok}`
    : `/api/export.csv?class_id=${classId}&month=${state.currentMonth}&token=${tok}`;
}

function allExportUrl() {
  const tok = encodeURIComponent(state.token);
  return state.reportAllMonths
    ? `/api/export.csv?token=${tok}`
    : `/api/export.csv?month=${state.currentMonth}&token=${tok}`;
}

async function shiftMonth(delta) {
  state.currentMonth = addMonths(state.currentMonth, delta);
  state.reportAllMonths = false;
  localStorage.setItem('lopnho_month', state.currentMonth);
  await refresh();
}

async function jumpThisMonth() {
  state.currentMonth = nowMonthStr();
  state.reportAllMonths = false;
  localStorage.setItem('lopnho_month', state.currentMonth);
  await refresh();
}


async function copyFromPrevMonth() {
  if (!state.classes.length) {
    toast('Chưa có lớp học nào để sao chép lịch.', 'info');
    return;
  }
  const fromMonth = addMonths(state.currentMonth, -1);
  const targetCid = state.calClassFilter ? Number(state.calClassFilter) : null;
  const scopeText = targetCid
    ? `lớp "${state.classes.find(c => c.id === targetCid)?.name || ''}"`
    : `tất cả ${state.classes.length} lớp`;
  const ok = await askConfirm({
    title: 'Chép lịch học từ tháng trước?',
    message: `Hệ thống sẽ tự tạo các buổi học theo đúng thứ trong tuần của ${monthLabel(fromMonth)} sang ${monthLabel(state.currentMonth)} cho ${scopeText} (không ghi đè buổi đã có).`,
    confirmText: 'Chép lịch ngay'
  });
  if (!ok) return;
  try {
    const res = await api('sessions/copy-month', {
      method: 'POST',
      body: JSON.stringify({ class_id: targetCid, from_month: fromMonth, to_month: state.currentMonth })
    });
    await refresh();
    toast(
      res.created > 0
        ? `Đã tạo thêm ${res.created} buổi học cho ${monthLabel(state.currentMonth)}.`
        : `Lịch ${monthLabel(state.currentMonth)} đã đầy đủ theo tháng trước rồi.`,
      res.created > 0 ? 'success' : 'info',
      'Đã đồng bộ lịch tháng'
    );
  } catch (err) {
    toast(err.message || 'Không thể chép lịch từ tháng trước.', 'error');
  }
}

async function toggleAllMonthsReport() {
  state.reportAllMonths = !state.reportAllMonths;
  await refresh();
}

async function refresh() {
  if (!state.token || !state.user) return;
  try {
    [state.classes, state.users] = await Promise.all([api('classes'), api('users')]);
    if (!state.classes.some(c => c.id === state.currentClassId)) {
      state.currentClassId = state.classes.length ? state.classes[0].id : null;
    }
    const m = state.currentMonth;
    const ovQuery = state.reportAllMonths ? '' : `?month=${m}`;
    if (state.currentClassId) {
      localStorage.setItem('lopnho_class_id', String(state.currentClassId));
      const cid = state.currentClassId;
      const repQuery = state.reportAllMonths ? `?class_id=${cid}` : `?class_id=${cid}&month=${m}`;
      [state.students, state.sessions, state.calendarSessions, state.reports, state.overviewReport, state.summary] = await Promise.all([
        api(`students?class_id=${cid}`),
        api(`sessions?class_id=${cid}&month=${m}`),
        api(`calendar?month=${m}`),
        api(`reports${repQuery}`),
        api(`reports/overview${ovQuery}`),
        api(`summary?class_id=${cid}&month=${m}`)
      ]);
    } else {
      localStorage.removeItem('lopnho_class_id');
      state.students = [];
      state.sessions = [];
      state.calendarSessions = await api(`calendar?month=${m}`);
      state.reports = [];
      state.overviewReport = { by_class: [], by_student: [], grand_present: 0, grand_absent: 0, grand_total: 0 };
      state.summary = { classes: 0, students: 0, sessions: 0, cancelled_sessions: 0, attendance: 0, revenue: 0 };
    }
    const dl = $('#student-directory-list');
    if (dl) {
      dl.innerHTML = (state.overviewReport?.by_student || [])
        .map(s => `<option value="${esc(s.name)}">${esc(s.phone || '')}</option>`)
        .join('');
    }
    render();
  } catch (e) {
    if (state.token) toast('Không tải được dữ liệu từ máy chủ.', 'error');
  }
}

async function selectClass(val, goOverview = false) {
  if (val === '__new__') {
    renderSwitchers();
    openClassModal();
    return;
  }
  const id = Number(val);
  if (!id) return;
  state.currentClassId = id;
  localStorage.setItem('lopnho_class_id', String(id));
  await refresh();
  const cls = currentClass();
  if (cls) toast(`Đang thao tác lớp "${cls.name}"`, 'info', 'Đã chuyển lớp học');
  if (goOverview) navigate('overview');
}

function renderSwitchers() {
  const cls = currentClass();
  const sideSel = $('#sidebar-class-select');
  const topSel = $('#topbar-class-select');
  const mText = monthLabel(state.currentMonth);

  $('#topbar-month-label').textContent = mText;
  $('#cal-month-heading').textContent = mText;
  $('#report-month-label').textContent = mText;
  $('#month-list-heading').textContent = `Danh sách buổi học các lớp · ${mText}`;
  $('#recent-sessions-title').textContent = `Lịch các lớp trong ${mText}`;
  $('#stat-sessions-label').textContent = `Buổi dạy (${mText.replace('Tháng ', 'T')})`;
  $('#stat-revenue-label').textContent = `Học phí (${mText.replace('Tháng ', 'T')})`;

  const allBtn = $('#toggle-all-months-btn');
  if (allBtn) allBtn.textContent = state.reportAllMonths ? `Chỉ xem ${mText}` : 'Xem tất cả tháng';
  $('#reports-period-note').textContent = state.reportAllMonths
    ? 'Đang tổng hợp toàn bộ các tháng'
    : `Kỳ tính học phí: ${mText}`;

  if (!state.classes.length) {
    const emptyOpt = '<option value="">Chưa có lớp học</option><option value="__new__">＋ Tạo lớp học mới...</option>';
    sideSel.innerHTML = emptyOpt;
    topSel.innerHTML = emptyOpt;
    $('#sidebar-class-meta').textContent = 'Nhấn "＋ Lớp mới" để bắt đầu';
  } else {
    const opts = state.classes
      .map(c => `<option value="${c.id}" ${c.id === state.currentClassId ? 'selected' : ''}>${esc(c.name)}</option>`)
      .join('') + '<option value="__new__">＋ Tạo lớp học mới...</option>';
    sideSel.innerHTML = opts;
    topSel.innerHTML = opts;
    sideSel.value = String(state.currentClassId);
    topSel.value = String(state.currentClassId);
    const metaParts = [];
    if (isAdmin() && cls?.teacher_name) metaParts.push(`GV: ${cls.teacher_name}`);
    else if (cls?.schedule) metaParts.push(cls.schedule);
    metaParts.push(`${cls?.student_count || 0} học sinh`);
    $('#sidebar-class-meta').textContent = metaParts.join(' · ');
  }

  // Calendar filters (All classes vs specific class, and Admin teacher filter)
  const calClassSel = $('#cal-class-filter');
  if (calClassSel) {
    calClassSel.innerHTML = `<option value="">Hiển thị: Tất cả các lớp (${state.classes.length})</option>` +
      state.classes.map(c => `<option value="${c.id}" ${String(c.id) === String(state.calClassFilter) ? 'selected' : ''}>Lọc lớp: ${esc(c.name)}</option>`).join('');
    calClassSel.value = state.calClassFilter;
  }
  const calTeacherSel = $('#cal-teacher-filter');
  if (calTeacherSel) {
    if (isAdmin()) {
      calTeacherSel.style.display = 'block';
      calTeacherSel.innerHTML = `<option value="">Tất cả giáo viên</option>` +
        state.users.map(u => `<option value="${u.id}" ${String(u.id) === String(state.calTeacherFilter) ? 'selected' : ''}>GV: ${esc(u.full_name)}</option>`).join('');
      calTeacherSel.value = state.calTeacherFilter;
    } else {
      calTeacherSel.style.display = 'none';
    }
  }

  $('#nav-class-count').textContent = state.classes.length;
  $('#nav-student-count').textContent = state.summary.students || 0;

  const classTag = cls ? `LỚP ĐANG CHỌN: ${cls.name}` : 'CHƯA CHỌN LỚP HỌC';
  $('#overview-eyebrow').textContent = classTag;
  $('#students-eyebrow').textContent = classTag;
  $('#sessions-eyebrow').textContent = isAdmin() ? 'LỊCH THÁNG TOÀN HỆ THỐNG' : 'LỊCH THÁNG CÁC LỚP CỦA BẠN';
  $('#reports-eyebrow').textContent = isAdmin() ? 'BÁO CÁO HỌC PHÍ TOÀN HỆ THỐNG' : 'BÁO CÁO HỌC PHÍ CÁC LỚP CỦA BẠN';

  $('#overview-sub').textContent = cls
    ? `Thống kê ${mText} của lớp ${cls.name}${isAdmin() ? ' · Phụ trách: ' + cls.teacher_name : ''}.`
    : 'Tạo lớp học hoặc nhờ Admin phân công lớp để bắt đầu.';
  $('#reports-class-label').textContent = cls
    ? `Chi tiết học phí · ${cls.name} (${state.reportAllMonths ? 'Tất cả tháng' : mText})`
    : 'Chi tiết học phí';

  const exportBtn = $('#export-csv-btn');
  const exportInline = $('#export-single-inline-btn');
  const exportAllBtn = $('#export-all-csv-btn');
  const exportStudentBtn = $('#export-student-summary-btn');

  if (cls) {
    const cUrl = classExportUrl(cls.id);
    exportBtn.href = cUrl;
    exportBtn.textContent = `↓ Xuất lớp ${cls.name}`;
    exportBtn.classList.remove('disabled');
    if (exportInline) exportInline.href = cUrl;
  } else {
    exportBtn.href = '#';
    exportBtn.textContent = '↓ Xuất lớp đang chọn';
    exportBtn.classList.add('disabled');
  }

  const aUrl = allExportUrl();
  if (state.classes.length) {
    if (exportAllBtn) { exportAllBtn.href = aUrl; exportAllBtn.classList.remove('disabled'); }
    if (exportStudentBtn) { exportStudentBtn.href = aUrl; exportStudentBtn.classList.remove('disabled'); }
  } else {
    if (exportAllBtn) { exportAllBtn.href = '#'; exportAllBtn.classList.add('disabled'); }
    if (exportStudentBtn) { exportStudentBtn.href = '#'; exportStudentBtn.classList.add('disabled'); }
  }

  $('#no-class-banner').innerHTML = cls
    ? ''
    : `<div class="no-class-card">
         <div>
           <b>Chưa có lớp học nào trong danh sách của bạn</b>
           <p>${isAdmin() ? 'Hãy tạo lớp học mới và phân công giáo viên phụ trách.' : 'Bạn có thể tạo lớp học mới hoặc liên hệ Admin để được phân công lớp.'}</p>
         </div>
         <button class="button primary" onclick="openClassModal()">＋ Tạo lớp & chọn lịch tháng</button>
       </div>`;
}

function buildCancelledBannerHtml(list) {
  if (!list.length) return '';
  const mText = monthLabel(state.currentMonth);
  return `<div class="cancelled-banner">
    <div class="cancelled-banner-head">
      <b>⚠ Thông báo lớp nghỉ đột xuất trong ${mText} (${list.length} buổi)</b>
    </div>
    <div class="cancelled-list">
      ${list.map(s => {
        const d = dateParts(s.date);
        return `<div class="cancelled-row">
          <span><b>[${esc(s.class_name)}]</b> ${esc(s.title)} · ${d.full} ${isAdmin() && s.teacher_name ? `(GV: ${esc(s.teacher_name)})` : ''} — Lý do: <em>${esc(s.cancel_reason || 'Nghỉ đột xuất')}</em></span>
          <button type="button" class="small-btn" onclick="openAttendance(${s.id})">Xem / Khôi phục</button>
        </div>`;
      }).join('')}
    </div>
  </div>`;
}

function render() {
  renderSwitchers();
  const s = state.summary;
  $('#stat-students').textContent = s.students || 0;
  $('#stat-sessions').textContent = s.sessions || 0;
  $('#stat-sessions-foot').textContent = s.cancelled_sessions > 0
    ? `${s.sessions} buổi dạy (+${s.cancelled_sessions} buổi nghỉ đột xuất)`
    : 'Buổi thực dạy của lớp đang chọn';
  $('#stat-attendance').textContent = s.attendance || 0;
  $('#stat-revenue').textContent = money(s.revenue || 0);

  const cancelledInMonth = state.calendarSessions.filter(x => x.cancelled);
  const bannerHtml = buildCancelledBannerHtml(cancelledInMonth);
  $('#overview-cancelled-alerts').innerHTML = bannerHtml;
  $('#calendar-cancelled-alerts').innerHTML = bannerHtml;

  renderRecent();
  renderClasses();
  renderStudents();
  renderMonthBoard();
  renderSessions();
  renderReports();
  renderUsers();
}

function renderRecent() {
  const mText = monthLabel(state.currentMonth);
  if (!state.classes.length) {
    $('#recent-sessions').innerHTML = empty('Tạo lớp học để lên lịch các buổi học trong tháng.');
    $('#recent-students').innerHTML = empty('Chưa có lớp học nào.');
    return;
  }
  const list = state.calendarSessions.slice(0, 6);
  $('#recent-sessions').innerHTML = list.length
    ? list.map(x => {
        const d = dateParts(x.date);
        let pillHtml;
        if (x.cancelled) {
          pillHtml = `<span class="cancel-tag">⚠ Nghỉ đột xuất</span>`;
        } else if (x.present > 0) {
          pillHtml = `<span class="attendance-pill">✓ ${x.present}/${x.total} có mặt</span>`;
        } else {
          pillHtml = `<span class="attendance-pill zero">Mặc định nghỉ (0/${x.total})</span>`;
        }
        return `<div class="session-row" style="cursor:pointer" onclick="openAttendance(${x.id})">
          <div class="datebox"><b>${d.day}</b><small>${d.month}</small></div>
          <div class="session-info">
            <b>[${esc(x.class_name)}] · ${esc(x.title)}</b>
            <small>${d.full}${x.cancelled ? ' · Lý do: ' + esc(x.cancel_reason) : ''}</small>
          </div>
          ${pillHtml}
        </div>`;
      }).join('')
    : empty(
        `Chưa có lịch học nào trong ${mText}.`,
        '<button class="button primary" onclick="openScheduleModal()">▦ Chọn lịch tháng ngay</button>'
      );

  const cls = currentClass();
  const st = state.students.slice(0, 5);
  $('#recent-students').innerHTML = st.length
    ? `<div class="table-wrap"><table><thead><tr><th>HỌC SINH (${esc(cls?.name || '')})</th><th>ĐIỆN THOẠI</th><th>ĐƠN GIÁ / BUỔI</th></tr></thead><tbody>${st.map(studentRow).join('')}</tbody></table></div>`
    : empty(cls ? `Lớp ${esc(cls.name)} chưa có học sinh.` : 'Chưa chọn lớp học.');
}

function studentRow(x) {
  return `<tr>
    <td><div class="student-cell"><span class="student-mini">${esc(initials(x.name))}</span><b>${esc(x.name)}</b></div></td>
    <td>${esc(x.phone || '—')}</td>
    <td>${money(x.rate)}</td>
  </tr>`;
}

function renderClasses() {
  const el = $('#classes-grid');
  if (!state.classes.length) {
    el.innerHTML = `<section class="panel" style="grid-column:1/-1">${empty(
      'Chưa có lớp học nào được tạo hoặc phân công cho tài khoản này.',
      '<button class="button primary" onclick="openClassModal()">＋ Tạo lớp học đầu tiên</button>'
    )}</section>`;
    return;
  }
  el.innerHTML = state.classes.map(c => {
    const selected = c.id === state.currentClassId;
    return `<article class="class-card ${selected ? 'selected' : ''}">
      <div class="class-card-top">
        <div class="class-card-title">
          <div class="class-badge-icon">${esc(initials(c.name))}</div>
          <div>
            <h3>${esc(c.name)}</h3>
            <small><span class="teacher-tag">GV: ${esc(c.teacher_name)}</span> · ${esc(c.schedule || 'Chưa đặt lịch cố định')} · ${money(c.default_rate)}/buổi</small>
          </div>
        </div>
        ${selected ? '<span class="active-pill">✓ Đang chọn</span>' : ''}
      </div>
      <div class="class-metrics">
        <div class="class-metric"><span>Học sinh</span><b>${c.student_count} bạn</b></div>
        <div class="class-metric"><span>Buổi thực dạy</span><b>${c.session_count} buổi${c.cancelled_count ? ` (+${c.cancelled_count} nghỉ ĐX)` : ''}</b></div>
        <div class="class-metric"><span>Tổng học phí</span><b>${money(c.revenue)}</b></div>
      </div>
      ${c.note ? `<p class="class-note">${esc(c.note)}</p>` : ''}
      <div class="class-card-actions">
        <button class="small-btn ${selected ? 'selected-btn' : 'select-btn'}" onclick="selectClass(${c.id}, true)">
          ${selected ? 'Mở lớp này →' : 'Chọn lớp này'}
        </button>
        <div class="class-card-btns">
          <a class="small-btn export-link" href="${classExportUrl(c.id)}" title="Xuất báo cáo học phí của lớp này">↓ Xuất CSV</a>
          <button class="small-btn" onclick="openClassModal(${c.id})">Sửa & Lịch</button>
          <button class="small-btn danger" title="Xóa lớp học" onclick="removeClass(${c.id})">Xóa</button>
        </div>
      </div>
    </article>`;
  }).join('');
}

function renderStudents() {
  const cls = currentClass();
  if (!cls) {
    $('#student-total').textContent = '';
    $('#students-table').innerHTML = empty(
      'Chưa có lớp học nào được chọn.',
      '<button class="button primary" onclick="openClassModal()">＋ Tạo lớp học</button>'
    );
    return;
  }
  const q = ($('#student-search')?.value || '').toLowerCase();
  const rows = state.students.filter(x => (x.name + ' ' + x.phone).toLowerCase().includes(q));
  $('#student-total').textContent = `${rows.length} học sinh`;
  $('#students-table').innerHTML = rows.length
    ? `<div class="table-wrap"><table><thead><tr><th>HỌC SINH</th><th>SỐ ĐIỆN THOẠI</th><th>TRẠNG THÁI</th><th>ĐƠN GIÁ / BUỔI</th><th>GHI CHÚ</th><th></th></tr></thead><tbody>${rows.map(x => `<tr>
        <td><div class="student-cell"><span class="student-mini">${esc(initials(x.name))}</span><div><b>${esc(x.name)}</b>${x.leave_note ? `<small class="student-leave-note">${esc(x.leave_note)}</small>` : ''}</div></div></td>
        <td>${esc(x.phone || '—')}</td>
        <td><span class="student-status ${x.study_status || 'studying'}">${x.study_status === 'paused' ? 'Tạm nghỉ' : x.study_status === 'quit' ? 'Đã nghỉ' : 'Đang học'}</span></td>
        <td>${money(x.rate)}</td>
        <td>${esc(x.note || '—')}</td>
        <td>
          <div class="row-actions">
            <button class="row-edit" title="Sửa thông tin" onclick="openStudent(${x.id})">Sửa</button>
            <button class="row-delete" title="Xóa khỏi lớp" onclick="removeStudent(${x.id})">×</button>
          </div>
        </td>
      </tr>`).join('')}</tbody></table></div>`
    : empty(q ? 'Không tìm thấy học sinh phù hợp.' : `Lớp ${esc(cls.name)} chưa có học sinh. Nhấn “Thêm học sinh” để bắt đầu.`);
}

/* Multi-class Monthly Calendar Board: shows EVERY class's sessions on each day + sudden cancellation alerts */
function renderMonthBoard() {
  const board = $('#month-calendar-board');
  if (!state.classes.length) {
    board.innerHTML = empty(
      'Chưa có lớp học nào để hiển thị tờ lịch tháng.',
      '<button class="button primary" onclick="openClassModal()">＋ Tạo lớp học</button>'
    );
    return;
  }
  const ym = state.currentMonth;
  const [y, m] = ym.split('-').map(Number);
  const totalDays = daysInMonth(ym);
  const firstPad = mondayIndex(y, m, 1);
  const today = todayStr();

  const calList = filteredCalendarSessions();
  const byDate = {};
  calList.forEach(s => {
    (byDate[s.date] = byDate[s.date] || []).push(s);
  });

  const headHtml = `<div class="board-head">${DOW_LABELS.map(d => `<span>${d}</span>`).join('')}</div>`;
  let cellsHtml = '';
  for (let i = 0; i < firstPad; i++) cellsHtml += '<div class="board-cell empty-pad"></div>';

  for (let day = 1; day <= totalDays; day++) {
    const dStr = `${ym}-${pad2(day)}`;
    const daySessions = byDate[dStr] || [];
    const isToday = dStr === today;
    // Prioritize sudden-cancellation classes first; cap at 4 chips/day for 30+ classes readability
    const ordered = daySessions.slice().sort((a, b) => Number(b.cancelled) - Number(a.cancelled));
    const MAX_CHIPS = 4;
    const shown = ordered.slice(0, MAX_CHIPS);
    const hiddenCount = ordered.length - shown.length;
    const chips = shown.map(s => {
      const colorCls = `cls-c${s.class_id % 5}`;
      if (s.cancelled) {
        return `<button type="button" class="cal-chip cancelled" onclick="event.stopPropagation(); openAttendance(${s.id})" title="Lớp ${esc(s.class_name)} nghỉ đột xuất: ${esc(s.cancel_reason)}">
          <b>⚠ ${esc(s.class_name)} · NGHỈ ĐX</b>
          <small>${esc(s.cancel_reason || 'Nghỉ đột xuất')}</small>
        </button>`;
      }
      const marked = s.present > 0;
      const sub = marked ? `✓ ${s.present}/${s.total} có mặt` : `Nghỉ · 0/${s.total}`;
      return `<button type="button" class="cal-chip ${colorCls} ${marked ? 'marked' : 'default-absent'}" onclick="event.stopPropagation(); openAttendance(${s.id})" title="Lớp ${esc(s.class_name)} — ${esc(s.title)}">
        <b>${esc(s.class_name)}</b>
        <small>${sub}</small>
      </button>`;
    }).join('') + (hiddenCount > 0 ? `<button type="button" class="cal-more-btn" onclick="event.stopPropagation(); openDayDetailModal('${dStr}')">+${hiddenCount} lớp khác →</button>` : '');

    cellsHtml += `<div class="board-cell ${isToday ? 'today' : ''} ${daySessions.length ? 'has-session' : ''}" onclick="handleBoardDayClick('${dStr}')">
      <div class="board-day-row">
        <span class="board-day-num">${day}</span>
        <span class="board-add-hint">＋ Buổi</span>
      </div>
      ${chips}
    </div>`;
  }
  board.innerHTML = headHtml + `<div class="board-grid">${cellsHtml}</div>`;
}

function handleBoardDayClick(dateStr) {
  const daySessions = filteredCalendarSessions().filter(s => s.date === dateStr);
  if (daySessions.length > 0) {
    openDayDetailModal(dateStr);
  } else {
    openSession(dateStr);
  }
}

function openDayDetailModal(dateStr) {
  const list = filteredCalendarSessions()
    .filter(s => s.date === dateStr)
    .sort((a, b) => Number(b.cancelled) - Number(a.cancelled));
  const d = dateParts(dateStr);
  $('#day-detail-eyebrow').textContent = `${list.length} LỚP TRONG NGÀY`;
  $('#day-detail-title').textContent = d.full;
  $('#day-detail-add-btn').onclick = () => {
    closeDialog('day-detail-dialog');
    openSession(dateStr);
  };
  $('#day-detail-list').innerHTML = list.length
    ? list.map(s => {
        const statusText = s.cancelled
          ? `⚠ NGHỈ ĐỘT XUẤT · ${esc(s.cancel_reason || 'Không rõ lý do')}`
          : (s.present > 0 ? `✓ ${s.present}/${s.total} có mặt` : `Mặc định nghỉ (0/${s.total})`);
        return `<div class="day-detail-row ${s.cancelled ? 'cancelled' : ''}">
          <div class="day-detail-info">
            <b>[${esc(s.class_name)}] · ${esc(s.title)}</b>
            <small>${isAdmin() && s.teacher_name ? `GV: ${esc(s.teacher_name)} · ` : ''}${statusText}</small>
          </div>
          <button type="button" class="small-btn select-btn" onclick="closeDialog('day-detail-dialog'); openAttendance(${s.id})">
            ${s.cancelled ? 'Chi tiết →' : 'Điểm danh →'}
          </button>
        </div>`;
      }).join('')
    : empty('Chưa có lớp học nào trong ngày này.');
  $('#day-detail-dialog').showModal();
  promoteToastLayer();
}

function renderSessions() {
  const el = $('#sessions-grid');
  const countEl = $('#month-sessions-count');
  const mText = monthLabel(state.currentMonth);
  if (!state.classes.length) {
    countEl.textContent = '';
    el.innerHTML = '';
    return;
  }
  const calList = filteredCalendarSessions();
  const cancelCnt = calList.filter(x => x.cancelled).length;
  countEl.textContent = `${calList.length} buổi trong ${mText}${cancelCnt ? ` (${cancelCnt} buổi nghỉ đột xuất)` : ''}`;
  if (!calList.length) {
    el.innerHTML = `<section class="panel" style="grid-column:1/-1">${empty(
      `Chưa có buổi học nào khớp bộ lọc trong ${mText}.`,
      '<button class="button primary" onclick="openScheduleModal()">▦ Chọn các ngày học trong tháng</button>'
    )}</section>`;
    return;
  }
  el.innerHTML = calList.map(x => {
    const d = dateParts(x.date);
    let statusLabel;
    if (x.cancelled) {
      statusLabel = `⚠ NGHỈ ĐỘT XUẤT (${esc(x.cancel_reason || 'Không rõ lý do')})`;
    } else if (x.present > 0) {
      statusLabel = `✓ ${x.present}/${x.total} có mặt`;
    } else {
      statusLabel = `Mặc định nghỉ (0/${x.total})`;
    }
    return `<article class="session-card" style="${x.cancelled ? 'border-color:#f5cbb0;background:#fffaf6' : ''}">
      <div class="datebox" style="${x.cancelled ? 'background:#ffeadb;color:#c24e0e' : ''}"><b>${d.day}</b><small>${d.month}</small></div>
      <div class="session-info">
        <b>[${esc(x.class_name)}] · ${esc(x.title)}</b>
        <small>${d.full}${isAdmin() && x.teacher_name ? ` · GV: ${esc(x.teacher_name)}` : ''} · ${statusLabel}</small>
      </div>
      <button class="attend-btn" style="${x.cancelled ? 'background:#fff1e7;border-color:#f5cbb0;color:#b8480a' : ''}" onclick="openAttendance(${x.id})">
        ${x.cancelled ? 'Chi tiết →' : 'Điểm danh →'}
      </button>
      <button class="row-delete" title="Xóa buổi học" onclick="removeSession(${x.id})">×</button>
    </article>`;
  }).join('');
}

function buildClassReportTableHtml(rows, className, totalSessions, cancelledSessions = 0) {
  if (!rows.length) {
    return empty(`Lớp ${esc(className)} chưa có học sinh để tính học phí.`);
  }
  const totalPresent = rows.reduce((s, x) => s + x.sessions, 0);
  const totalAbsent = rows.reduce((s, x) => s + x.absent, 0);
  const totalMoney = rows.reduce((s, x) => s + x.total, 0);
  const cancelNote = cancelledSessions > 0 ? ` · ${cancelledSessions} buổi lớp nghỉ đột xuất` : '';
  return `<div class="table-wrap"><table>
    <thead><tr><th>HỌC SINH</th><th>SỐ ĐIỆN THOẠI</th><th>CÓ MẶT / BUỔI DẠY</th><th>NGHỈ (MẶC ĐỊNH)</th><th>ĐƠN GIÁ / BUỔI</th><th>TỔNG TIỀN HỌC SINH</th></tr></thead>
    <tbody>
      ${rows.map(x => `<tr>
        <td><div class="student-cell"><span class="student-mini">${esc(initials(x.name))}</span><b>${esc(x.name)}</b></div></td>
        <td>${esc(x.phone || '—')}</td>
        <td><span class="present-pill">✓ ${x.sessions} / ${x.total_sessions} buổi</span></td>
        <td><span class="absent-pill">${x.absent} buổi nghỉ</span></td>
        <td>${money(x.rate)}</td>
        <td class="money-cell"><span class="total-highlight">${money(x.total)}</span></td>
      </tr>`).join('')}
      <tr style="background:#faf9fe;font-weight:700">
        <td colspan="2"><b>Tổng cộng lớp ${esc(className)} (${totalSessions} buổi dạy${cancelNote})</b></td>
        <td><b>${totalPresent} lượt có mặt</b></td>
        <td><b>${totalAbsent} lượt nghỉ</b></td>
        <td>—</td>
        <td class="money-cell"><b class="total-highlight">${money(totalMoney)}</b></td>
      </tr>
    </tbody>
  </table></div>`;
}

function renderReports() {
  const ov = state.overviewReport || { by_class: [], by_student: [], grand_present: 0, grand_absent: 0, grand_total: 0 };
  const periodText = state.reportAllMonths ? 'Tất cả các tháng' : monthLabel(state.currentMonth);

  const stEl = $('#student-totals-table');
  if (stEl) {
    if (!ov.by_student.length) {
      stEl.innerHTML = empty('Chưa có học sinh nào trong các lớp để tổng hợp học phí.');
    } else {
      stEl.innerHTML = `<div class="table-wrap"><table>
        <thead><tr><th>HỌC SINH</th><th>SỐ ĐIỆN THOẠI</th><th>CHI TIẾT TỪNG LỚP THEO HỌC</th><th>TỔNG CÓ MẶT</th><th>TỔNG NGHỈ</th><th>TỔNG TIỀN HỌC PHÍ</th></tr></thead>
        <tbody>
          ${ov.by_student.map(st => `<tr>
            <td><div class="student-cell"><span class="student-mini">${esc(initials(st.name))}</span><b>${esc(st.name)}</b></div></td>
            <td>${esc(st.phone || '—')}</td>
            <td><div class="breakdown-list">${st.breakdown.map(b => `<span class="bd-chip">${esc(b.class_name)}: ${b.sessions} buổi (${money(b.total)})</span>`).join('')}</div></td>
            <td><span class="present-pill">✓ ${st.present_sessions} buổi</span></td>
            <td><span class="absent-pill">${st.absent_sessions} buổi</span></td>
            <td class="money-cell"><span class="total-highlight">${money(st.total_tuition)}</span></td>
          </tr>`).join('')}
          <tr style="background:#f6f4ff;font-weight:700">
            <td colspan="3"><b>TỔNG CỘNG TOÀN BỘ HỌC SINH (${periodText})</b></td>
            <td><b>${ov.grand_present} buổi</b></td>
            <td><b>${ov.grand_absent} buổi</b></td>
            <td class="money-cell"><b class="total-highlight">${money(ov.grand_total)}</b></td>
          </tr>
        </tbody>
      </table></div>`;
    }
  }

  const listEl = $('#per-class-reports-list');
  const countEl = $('#report-classes-count');
  if (countEl) countEl.textContent = `${ov.by_class.length} lớp học · ${periodText}`;
  if (listEl) {
    if (!ov.by_class.length) {
      listEl.innerHTML = `<section class="panel">${empty('Chưa có lớp học nào.')}</section>`;
    } else {
      listEl.innerHTML = ov.by_class.map(grp => `<section class="panel table-panel">
        <div class="table-tools">
          <div>
            <b>Lớp: ${esc(grp.class_name)} ${isAdmin() ? `<span class="teacher-tag">GV: ${esc(grp.teacher_name)}</span>` : ''}</b>
            <small class="tool-sub">${esc(grp.schedule || 'Chưa đặt lịch')} · ${grp.total_sessions} buổi dạy${grp.cancelled_sessions ? ` (+${grp.cancelled_sessions} buổi nghỉ đột xuất)` : ''} · Tổng thu lớp: <b>${money(grp.class_total)}</b></small>
          </div>
          <a class="small-btn select-btn export-link" href="${classExportUrl(grp.class_id)}">↓ Xuất CSV lớp ${esc(grp.class_name)}</a>
        </div>
        ${buildClassReportTableHtml(grp.students, grp.class_name, grp.total_sessions, grp.cancelled_sessions)}
      </section>`).join('');
    }
  }

  const singleEl = $('#reports-table');
  const cls = currentClass();
  if (singleEl) {
    if (!cls) {
      singleEl.innerHTML = empty('Hãy tạo và chọn một lớp học để xem báo cáo học phí.');
    } else {
      const classSessions = state.reports[0]?.total_sessions ?? state.summary.sessions ?? 0;
      const cancelledSes = state.reports[0]?.cancelled_sessions ?? state.summary.cancelled_sessions ?? 0;
      singleEl.innerHTML = buildClassReportTableHtml(state.reports, cls.name, classSessions, cancelledSes);
    }
  }
}

function renderUsers() {
  const el = $('#users-table');
  if (!el || !isAdmin()) return;
  $('#users-total-label').textContent = `${state.users.length} tài khoản`;
  el.innerHTML = `<div class="table-wrap"><table>
    <thead><tr><th>HỌ VÀ TÊN</th><th>TÊN ĐĂNG NHẬP</th><th>PHÂN QUYỀN</th><th>SỐ LỚP PHỤ TRÁCH</th><th></th></tr></thead>
    <tbody>
      ${state.users.map(u => `<tr>
        <td><div class="student-cell"><span class="student-mini">${esc(initials(u.full_name))}</span><b>${esc(u.full_name)}</b></div></td>
        <td><code>${esc(u.username)}</code></td>
        <td><span class="role-badge ${u.role}">${u.role === 'admin' ? 'Quản trị viên (Admin)' : 'Giáo viên'}</span></td>
        <td>${u.class_count} lớp</td>
        <td>
          <div class="row-actions">
            <button class="row-edit" onclick="openUserModal(${u.id})">Sửa / Đặt lại MK</button>
            ${u.id !== state.user.id ? `<button class="row-delete" title="Xóa tài khoản" onclick="removeUser(${u.id})">×</button>` : ''}
          </div>
        </td>
      </tr>`).join('')}
    </tbody>
  </table></div>`;
}
function navigate(page) {
  if (page === 'users' && !isAdmin()) return;
  document.querySelectorAll('.nav-item').forEach(x => x.classList.toggle('active', x.dataset.page === page));
  document.querySelectorAll('.page').forEach(x => x.classList.toggle('active', x.id === 'page-' + page));
  $('#crumb-title').textContent = {
    overview: 'Tổng quan',
    classes: 'Quản lý lớp',
    students: 'Học sinh',
    sessions: 'Lịch tháng các lớp',
    reports: 'Báo cáo học phí',
    users: 'Tài khoản Giáo viên'
  }[page];
  window.scrollTo(0, 0);
}
document.querySelectorAll('.nav-item').forEach(x => (x.onclick = () => navigate(x.dataset.page)));

function clearFormErrors(form) {
  form.querySelectorAll('.input-error').forEach(el => el.classList.remove('input-error'));
}

/* Multi-Date Monthly Schedule Picker */
function datesOfWeekdayInMonth(ym, wd) {
  const [y, m] = ym.split('-').map(Number);
  const total = daysInMonth(ym);
  const list = [];
  for (let d = 1; d <= total; d++) {
    if (mondayIndex(y, m, d) === wd) list.push(`${ym}-${pad2(d)}`);
  }
  return list;
}

function renderMiniMultiPicker(kind) {
  const p = pickers[kind];
  const ym = p.month;
  const [y, m] = ym.split('-').map(Number);
  const total = daysInMonth(ym);
  const firstPad = mondayIndex(y, m, 1);
  const today = todayStr();

  $(`#${kind}-picker-month-label`).textContent = monthLabel(ym);
  $(`#${kind}-weekday-chips`).innerHTML = DOW_LABELS.map((lbl, wd) => {
    const wdDates = datesOfWeekdayInMonth(ym, wd);
    const allSelected = wdDates.length > 0 && wdDates.every(d => p.selected.has(d));
    return `<button type="button" class="wd-chip ${allSelected ? 'active' : ''}" onclick="togglePickerWeekday('${kind}', ${wd})">${lbl}</button>`;
  }).join('');

  let html = DOW_LABELS.map(d => `<span class="mini-cal-dow">${d}</span>`).join('');
  for (let i = 0; i < firstPad; i++) html += '<span class="mini-pad"></span>';
  let monthCount = 0;
  for (let d = 1; d <= total; d++) {
    const dStr = `${ym}-${pad2(d)}`;
    const sel = p.selected.has(dStr);
    if (sel) monthCount++;
    const hasAtt = p.marked.has(dStr);
    const isToday = dStr === today;
    html += `<button type="button" class="mini-day ${sel ? 'selected' : ''} ${isToday ? 'today' : ''}" onclick="togglePickerDate('${kind}', '${dStr}')">
      ${d}
      ${hasAtt ? '<i class="has-att-dot" title="Đã có điểm danh"></i>' : ''}
    </button>`;
  }
  $(`#${kind}-mini-cal`).innerHTML = html;
  $(`#${kind}-picker-summary`).textContent = `Đã chọn ${monthCount} ngày học trong ${monthLabel(ym)}`;
}

async function preloadPickerMonthFromDb(kind, classId, ym) {
  const p = pickers[kind];
  if (!classId || p.loadedMonths?.has(ym)) return;
  p.loadedMonths.add(ym);
  try {
    const rows = await api(`sessions?class_id=${classId}&month=${ym}`);
    rows.forEach(r => {
      p.selected.add(r.date);
      if (r.present > 0) p.marked.add(r.date);
    });
  } catch {}
}

async function shiftPickerMonth(kind, delta) {
  const p = pickers[kind];
  p.month = addMonths(p.month, delta);
  if (p.classId) await preloadPickerMonthFromDb(kind, p.classId, p.month);
  renderMiniMultiPicker(kind);
}

function togglePickerWeekday(kind, wd) {
  const p = pickers[kind];
  const wdDates = datesOfWeekdayInMonth(p.month, wd);
  const allSelected = wdDates.every(d => p.selected.has(d));
  wdDates.forEach(d => {
    if (allSelected) p.selected.delete(d);
    else p.selected.add(d);
  });
  p.touchedMonths.add(p.month);
  renderMiniMultiPicker(kind);
}

function togglePickerDate(kind, dateStr) {
  const p = pickers[kind];
  if (p.selected.has(dateStr)) p.selected.delete(dateStr);
  else p.selected.add(dateStr);
  p.touchedMonths.add(dateStr.slice(0, 7));
  renderMiniMultiPicker(kind);
}

function clearPickerDates(kind) {
  const p = pickers[kind];
  const prefix = p.month + '-';
  Array.from(p.selected).forEach(d => { if (d.startsWith(prefix)) p.selected.delete(d); });
  p.touchedMonths.add(p.month);
  renderMiniMultiPicker(kind);
}

function deriveScheduleSummary(selectedSet, ym, timeSlot, fallbackSchedule = '') {
  const prefix = ym + '-';
  const monthDates = Array.from(selectedSet).filter(d => d.startsWith(prefix)).sort();
  const wds = [];
  DOW_LABELS.forEach((lbl, wd) => {
    const allWd = datesOfWeekdayInMonth(ym, wd);
    if (allWd.length > 0 && allWd.every(d => selectedSet.has(d))) wds.push(lbl);
  });
  const parts = [];
  if (wds.length) parts.push(wds.join(', '));
  else if (monthDates.length) parts.push(`${monthDates.length} buổi/${ym.split('-')[1]}`);
  else if (fallbackSchedule) return fallbackSchedule;
  if (timeSlot.trim()) parts.push(timeSlot.trim());
  return parts.join(' · ');
}

async function syncPickerToServer(kind, classId, timeNote, syncRemoved) {
  const p = pickers[kind];
  for (const ym of Array.from(p.touchedMonths)) {
    const prefix = ym + '-';
    const dates = Array.from(p.selected).filter(d => d.startsWith(prefix)).sort();
    await api('sessions/batch', {
      method: 'POST',
      body: JSON.stringify({ class_id: classId, month: ym, dates, time_note: timeNote || '', sync_removed: syncRemoved })
    });
  }
}

async function openClassModal(editId = null) {
  const form = $('#class-form');
  form.reset();
  clearFormErrors(form);
  form.dataset.editId = editId ? String(editId) : '';

  const tWrap = $('#class-teacher-wrap');
  const tSel = $('#class-teacher-select');
  if (isAdmin()) {
    tWrap.style.display = 'block';
    tSel.innerHTML = `<option value="">Chưa phân công</option>` + state.users.filter(u => u.role === 'teacher')
      .map(u => `<option value="${u.id}">${esc(u.full_name)} (${u.role === 'admin' ? 'Admin' : 'GV'})</option>`)
      .join('');
    const currentTeacherId = editId ? state.classes.find(c => c.id === Number(editId))?.teacher_id : null;
    tSel.value = currentTeacherId ? String(currentTeacherId) : '';
  } else {
    tWrap.style.display = 'none';
  }

  pickers.class = {
    classId: editId || null,
    month: state.currentMonth,
    selected: new Set(),
    marked: new Set(),
    touchedMonths: new Set(),
    loadedMonths: new Set()
  };

  if (editId) {
    const cls = state.classes.find(c => c.id === editId);
    if (!cls) return;
    $('#class-dialog-title').textContent = 'Chỉnh sửa lớp & lịch tháng';
    form.elements.name.value = cls.name;
    form.elements.default_rate.value = cls.default_rate;
    form.elements.note.value = cls.note;
    if (isAdmin() && cls.teacher_id) tSel.value = String(cls.teacher_id);
    if (cls.schedule && cls.schedule.includes('·')) {
      form.elements.time_slot.value = cls.schedule.split('·').slice(1).join('·').trim();
    }
    await preloadPickerMonthFromDb('class', editId, state.currentMonth);
  } else {
    $('#class-dialog-title').textContent = 'Tạo lớp học mới';
    form.elements.default_rate.value = '';
  }

  renderMiniMultiPicker('class');
  $('#class-dialog').showModal();
  promoteToastLayer();
}

async function loadSchedulePickerForClass(cid) {
  const cls = state.classes.find(c => c.id === Number(cid));
  if (!cls) return;
  $('#schedule-dialog-eyebrow').textContent = `LỚP: ${cls.name}`;
  const defaultTime = cls.schedule && cls.schedule.includes('·')
    ? cls.schedule.split('·').slice(1).join('·').trim()
    : '';
  $('#schedule-time-note').value = defaultTime;
  pickers.sched = {
    classId: cls.id,
    month: state.currentMonth,
    selected: new Set(),
    marked: new Set(),
    touchedMonths: new Set([state.currentMonth]),
    loadedMonths: new Set()
  };
  await preloadPickerMonthFromDb('sched', cls.id, state.currentMonth);
  renderMiniMultiPicker('sched');
}

async function onScheduleClassChange(cid) {
  await loadSchedulePickerForClass(Number(cid));
}

async function openScheduleModal() {
  if (!state.classes.length) {
    openClassModal();
    toast('Hãy tạo lớp học trước để chọn lịch trong tháng.', 'info', 'Chưa có lớp học');
    return;
  }
  const targetCid = Number(state.calClassFilter) || state.currentClassId || state.classes[0].id;
  const sel = $('#schedule-class-select');
  sel.innerHTML = state.classes.map(c => `<option value="${c.id}">${esc(c.name)}</option>`).join('');
  sel.value = String(targetCid);
  await loadSchedulePickerForClass(targetCid);
  $('#schedule-dialog').showModal();
  promoteToastLayer();
}

async function saveScheduleModal() {
  const cid = Number($('#schedule-class-select').value);
  const cls = state.classes.find(c => c.id === cid);
  if (!cls) return;
  const timeNote = $('#schedule-time-note').value.trim();
  try {
    await syncPickerToServer('sched', cls.id, timeNote, true);
    state.currentMonth = pickers.sched.month;
    localStorage.setItem('lopnho_month', state.currentMonth);
    closeDialog('schedule-dialog');
    toast(`Đã cập nhật lịch học ${monthLabel(state.currentMonth)} cho lớp ${cls.name}.`, 'success');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể lưu lịch tháng.', 'error');
  }
}

/* Single-date Custom Monthly Calendar Picker */
function renderSingleDatePicker() {
  const ym = singlePickerMonth;
  const [y, m] = ym.split('-').map(Number);
  const total = daysInMonth(ym);
  const firstPad = mondayIndex(y, m, 1);
  const today = todayStr();

  $('#single-date-month-label').textContent = monthLabel(ym);
  let html = DOW_LABELS.map(d => `<span class="mini-cal-dow">${d}</span>`).join('');
  for (let i = 0; i < firstPad; i++) html += '<span class="mini-pad"></span>';
  for (let d = 1; d <= total; d++) {
    const dStr = `${ym}-${pad2(d)}`;
    const sel = dStr === singleSelectedDate;
    const isToday = dStr === today;
    html += `<button type="button" class="mini-day ${sel ? 'selected' : ''} ${isToday ? 'today' : ''}" onclick="pickSingleDate('${dStr}')">${d}</button>`;
  }
  $('#single-date-cal').innerHTML = html;
}

function shiftSingleDateMonth(delta) {
  singlePickerMonth = addMonths(singlePickerMonth, delta);
  renderSingleDatePicker();
}

function pickSingleDate(dateStr) {
  singleSelectedDate = dateStr;
  $('#single-session-date').value = dateStr;
  const form = $('#session-form');
  const [, mm, dd] = dateStr.split('-');
  if (!form.elements.title.value.trim() || /^Buổi \d{2}\/\d{2}$/.test(form.elements.title.value.trim())) {
    form.elements.title.value = `Buổi ${dd}/${mm}`;
  }
  renderSingleDatePicker();
}

function openStudent(editId = null) {
  const cls = currentClass();
  if (!cls) {
    openClassModal();
    toast('Hãy tạo lớp học trước khi thêm học sinh.', 'info', 'Chưa có lớp học');
    return;
  }
  const form = $('#student-form');
  form.reset();
  clearFormErrors(form);
  form.dataset.editId = editId ? String(editId) : '';
  $('#student-dialog-class').textContent = `LỚP: ${cls.name}`;
  if (editId) {
    const st = state.students.find(s => s.id === editId);
    if (!st) return;
    $('#student-dialog-title').textContent = 'Cập nhật học sinh';
    form.elements.name.value = st.name;
    form.elements.phone.value = st.phone;
    form.elements.rate.value = st.rate;
    form.elements.note.value = st.note;
    form.elements.study_status.value = st.study_status || 'studying';
    form.elements.leave_note.value = st.leave_note || '';
  } else {
    $('#student-dialog-title').textContent = 'Thêm học sinh';
    if (cls.default_rate > 0) form.elements.rate.value = cls.default_rate;
  }
  $('#student-dialog').showModal();
  promoteToastLayer();
}

function openSession(prefillDate = null) {
  if (!state.classes.length) {
    openClassModal();
    toast('Hãy tạo lớp học trước khi tạo buổi học.', 'info', 'Chưa có lớp học');
    return;
  }
  const form = $('#session-form');
  form.reset();
  clearFormErrors(form);
  const cSel = $('#single-session-class');
  cSel.innerHTML = state.classes.map(c => `<option value="${c.id}">${esc(c.name)}</option>`).join('');
  const preferredCid = Number(state.calClassFilter) || state.currentClassId || state.classes[0].id;
  cSel.value = String(preferredCid);

  const defaultD = prefillDate || (state.currentMonth === nowMonthStr() ? todayStr() : `${state.currentMonth}-01`);
  singlePickerMonth = defaultD.slice(0, 7);
  pickSingleDate(defaultD);
  $('#session-dialog').showModal();
  promoteToastLayer();
}

function closeDialog(id) { $('#' + id).close(); }

['class-dialog', 'schedule-dialog', 'student-dialog', 'session-dialog', 'attendance-dialog', 'cancel-session-dialog', 'day-detail-dialog', 'user-dialog', 'password-dialog'].forEach(id => {
  const dlg = $('#' + id);
  if (dlg) dlg.addEventListener('click', e => { if (e.target === dlg) dlg.close(); });
});

$('#class-form').onsubmit = async e => {
  e.preventDefault();
  const form = e.currentTarget;
  const nameVal = form.elements.name.value.trim();
  if (!nameVal) { flagInvalid(form.elements.name, 'Vui lòng nhập tên lớp học.'); return; }
  const rateRaw = form.elements.default_rate.value.trim();
  const rateNum = rateRaw === '' ? 0 : Number(rateRaw);
  if (Number.isNaN(rateNum) || rateNum < 0) {
    flagInvalid(form.elements.default_rate, 'Học phí mặc định phải là số từ 0 trở lên.');
    return;
  }
  const timeSlot = form.elements.time_slot.value.trim();
  const editId = form.dataset.editId;
  const existingCls = editId ? state.classes.find(c => c.id === Number(editId)) : null;
  const scheduleStr = deriveScheduleSummary(pickers.class.selected, pickers.class.month, timeSlot, existingCls?.schedule || '');
  const teacherId = isAdmin() ? ($('#class-teacher-select').value ? Number($('#class-teacher-select').value) : null) : state.user.id;

  const payload = { name: nameVal, schedule: scheduleStr, default_rate: rateNum, note: form.elements.note.value.trim(), teacher_id: teacherId };
  try {
    let targetClassId;
    if (editId) {
      targetClassId = Number(editId);
      await api(`classes/${targetClassId}`, { method: 'PUT', body: JSON.stringify(payload) });
      if (pickers.class.touchedMonths.size > 0) await syncPickerToServer('class', targetClassId, timeSlot, true);
      toast(`Đã lưu lớp "${nameVal}" và lịch học.`, 'success');
    } else {
      const res = await api('classes', { method: 'POST', body: JSON.stringify(payload) });
      targetClassId = res.id;
      state.currentClassId = targetClassId;
      if (pickers.class.selected.size > 0) {
        Array.from(pickers.class.selected).forEach(d => pickers.class.touchedMonths.add(d.slice(0, 7)));
        await syncPickerToServer('class', targetClassId, timeSlot, false);
      }
      state.currentMonth = pickers.class.month;
      localStorage.setItem('lopnho_month', state.currentMonth);
      toast(`Đã tạo lớp "${nameVal}" kèm ${pickers.class.selected.size} buổi học.`, 'success');
    }
    closeDialog('class-dialog');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể lưu lớp học.', 'error');
  }
};

$('#student-form').onsubmit = async e => {
  e.preventDefault();
  const cls = currentClass();
  if (!cls) return;
  const form = e.currentTarget;
  const nameVal = form.elements.name.value.trim();
  if (!nameVal) { flagInvalid(form.elements.name, 'Vui lòng nhập họ và tên học sinh.'); return; }
  const rateRaw = form.elements.rate.value.trim();
  const rateNum = Number(rateRaw);
  if (rateRaw === '' || Number.isNaN(rateNum) || rateNum < 0) {
    flagInvalid(form.elements.rate, 'Vui lòng nhập học phí mỗi buổi hợp lệ.');
    return;
  }
  const data = Object.fromEntries(new FormData(form));
  data.name = nameVal;
  data.rate = rateNum;
  const editId = form.dataset.editId;
  try {
    if (editId) {
      await api(`students/${editId}`, { method: 'PUT', body: JSON.stringify(data) });
      toast(`Đã cập nhật hồ sơ của ${nameVal}.`, 'success');
    } else {
      data.class_id = cls.id;
      await api('students', { method: 'POST', body: JSON.stringify(data) });
      toast(`Đã thêm ${nameVal} vào lớp ${cls.name}.`, 'success');
    }
    closeDialog('student-dialog');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể lưu học sinh.', 'error');
  }
};

$('#session-form').onsubmit = async e => {
  e.preventDefault();
  const form = e.currentTarget;
  const cid = Number($('#single-session-class').value);
  const cls = state.classes.find(c => c.id === cid);
  if (!cls) return;
  const titleVal = form.elements.title.value.trim();
  if (!titleVal) { flagInvalid(form.elements.title, 'Vui lòng nhập tên buổi học.'); return; }
  const dateVal = $('#single-session-date').value.trim();
  if (!dateVal) { toast('Vui lòng chọn ngày học trên lịch.', 'warning'); return; }
  try {
    await api('sessions', { method: 'POST', body: JSON.stringify({ class_id: cls.id, title: titleVal, date: dateVal }) });
    state.currentMonth = dateVal.slice(0, 7);
    localStorage.setItem('lopnho_month', state.currentMonth);
    closeDialog('session-dialog');
    toast(`Đã thêm "${titleVal}" cho lớp ${cls.name}.`, 'success');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể tạo buổi học.', 'error');
  }
};

/* Attendance & Sudden Cancellation ("Nghỉ đột xuất") Flows */
async function openAttendance(id) {
  const ses = findSessionById(id);
  const className = ses?.class_name || currentClass()?.name || 'Lớp học';
  $('#attendance-eyebrow').textContent = `LỚP: ${className}`;
  $('#attendance-title').textContent = ses ? ses.title : 'Điểm danh';
  $('#attendance-date-sub').textContent = ses ? `${dateParts(ses.date).full}${ses.teacher_name ? ' · GV: ' + ses.teacher_name : ''}` : '';
  $('#attendance-dialog').dataset.id = String(id);

  $('#attendance-delete-btn').onclick = async () => {
    closeDialog('attendance-dialog');
    await removeSession(id);
  };

  const cancelBtn = $('#attendance-cancel-toggle-btn');
  const cancelBox = $('#attendance-cancelled-box');
  const toolbar = $('#attendance-toolbar');

  if (ses?.cancelled) {
    cancelBox.innerHTML = `<div class="cancelled-modal-notice">
      <span>⚠ <b>Lớp nghỉ đột xuất</b> · Lý do: <b>${esc(ses.cancel_reason || 'Nghỉ đột xuất')}</b> (Không tính học phí)</span>
    </div>`;
    toolbar.style.display = 'none';
    $('#attendance-list').innerHTML = empty('Buổi học đang được báo Nghỉ đột xuất. Khôi phục buổi học nếu lớp dạy bình thường trở lại.');
    cancelBtn.textContent = '↺ Khôi phục buổi học';
    cancelBtn.onclick = () => restoreCancelledSession(id);
  } else {
    cancelBox.innerHTML = '';
    toolbar.style.display = 'flex';
    cancelBtn.textContent = '⚠ Báo lớp nghỉ đột xuất';
    cancelBtn.onclick = () => openCancelSessionModal(id);
    await renderAttendanceRoster(id);
  }

  $('#attendance-dialog').showModal();
  promoteToastLayer();
}

function openCancelSessionModal(sid) {
  const ses = findSessionById(sid);
  const form = $('#cancel-session-form');
  form.reset();
  clearFormErrors(form);
  form.dataset.sid = String(sid);
  $('#cancel-dialog-eyebrow').textContent = ses ? `LỚP: ${ses.class_name} · ${dateParts(ses.date).full}` : 'BÁO NGHỈ ĐỘT XUẤT';
  $('#cancel-session-dialog').showModal();
  promoteToastLayer();
}

function pickCancelReason(text) {
  const input = $('#cancel-session-form').elements.reason;
  input.value = text;
  input.classList.remove('input-error');
}

$('#cancel-session-form').onsubmit = async e => {
  e.preventDefault();
  const form = e.currentTarget;
  const sid = Number(form.dataset.sid);
  const reason = form.elements.reason.value.trim();
  if (!reason) {
    flagInvalid(form.elements.reason, 'Vui lòng nhập hoặc chọn lý do lớp nghỉ đột xuất.');
    return;
  }
  try {
    await api(`sessions/${sid}/cancel`, {
      method: 'PUT',
      body: JSON.stringify({ cancelled: true, reason })
    });
    const ses = findSessionById(sid);
    closeDialog('cancel-session-dialog');
    closeDialog('attendance-dialog');
    toast(`Đã báo lớp ${ses?.class_name || ''} nghỉ đột xuất trên lịch tháng (${reason}).`, 'warning', 'Đã báo nghỉ đột xuất');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể cập nhật trạng thái nghỉ đột xuất.', 'error');
  }
};

async function restoreCancelledSession(sid) {
  try {
    await api(`sessions/${sid}/cancel`, {
      method: 'PUT',
      body: JSON.stringify({ cancelled: false, reason: '' })
    });
    toast('Đã khôi phục buổi học trở lại bình thường.', 'success');
    await refresh();
    await openAttendance(sid);
  } catch (err) {
    toast(err.message || 'Không thể khôi phục buổi học.', 'error');
  }
}

async function renderAttendanceRoster(id) {
  const rows = await api(`sessions/${id}/roster`);
  $('#attendance-list').innerHTML = rows.length
    ? rows.map(x => `<div class="attendance-item">
        <span class="student-mini">${esc(initials(x.name))}</span>
        <span>${esc(x.name)}</span>
        <button type="button" class="check ${x.present ? 'on' : 'off'}" onclick="toggleAttendance(${id}, ${x.id}, this)">
          ${x.present ? '✓ Có mặt' : '✕ Nghỉ (mặc định)'}
        </button>
      </div>`).join('')
    : empty('Chưa có học sinh trong lớp này. Hãy thêm học sinh trước.');
}

async function toggleAttendance(sid, studentId, btn) {
  const present = !btn.classList.contains('on');
  try {
    await api(`sessions/${sid}/attendance/${studentId}`, {
      method: 'PUT',
      body: JSON.stringify({ present })
    });
    btn.classList.toggle('on', present);
    btn.classList.toggle('off', !present);
    btn.textContent = present ? '✓ Có mặt' : '✕ Nghỉ (mặc định)';
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể điểm danh.', 'error');
  }
}

async function markAllInDialog(present) {
  const sid = Number($('#attendance-dialog').dataset.id);
  if (!sid) return;
  try {
    await api(`sessions/${sid}/attendance-all`, {
      method: 'PUT',
      body: JSON.stringify({ present })
    });
    await renderAttendanceRoster(sid);
    await refresh();
    toast(present ? 'Đã đánh dấu Có mặt cho cả lớp.' : 'Đã đặt cả lớp về trạng thái Nghỉ.', 'info', 'Đã cập nhật điểm danh');
  } catch (err) {
    toast(err.message || 'Không thể cập nhật điểm danh.', 'error');
  }
}

/* Admin Account Management & Password Change */
function openUserModal(editId = null) {
  if (!isAdmin()) return;
  const form = $('#user-form');
  form.reset();
  clearFormErrors(form);
  form.dataset.editId = editId ? String(editId) : '';
  if (editId) {
    const u = state.users.find(x => x.id === editId);
    if (!u) return;
    $('#user-dialog-title').textContent = 'Cập nhật tài khoản';
    form.elements.username.value = u.username;
    form.elements.username.disabled = true;
    form.elements.full_name.value = u.full_name;
    form.elements.role.value = u.role;
    $('#user-pw-label').innerHTML = 'Đặt lại mật khẩu mới (để trống nếu giữ nguyên)';
  } else {
    $('#user-dialog-title').textContent = 'Tạo tài khoản Giáo viên / Admin';
    form.elements.username.disabled = false;
    form.elements.role.value = 'teacher';
    $('#user-pw-label').innerHTML = 'Mật khẩu khởi tạo <span class="req">*</span>';
  }
  $('#user-dialog').showModal();
  promoteToastLayer();
}

$('#user-form').onsubmit = async e => {
  e.preventDefault();
  const form = e.currentTarget;
  const editId = form.dataset.editId;
  const fullName = form.elements.full_name.value.trim();
  const role = form.elements.role.value;
  const pw = form.elements.password.value.trim();
  if (!editId) {
    const uname = form.elements.username.value.trim();
    if (uname.length < 3) { flagInvalid(form.elements.username, 'Tên đăng nhập cần ít nhất 3 ký tự.'); return; }
    if (!fullName) { flagInvalid(form.elements.full_name, 'Vui lòng nhập họ và tên hiển thị.'); return; }
    if (pw.length < 4) { flagInvalid(form.elements.password, 'Mật khẩu cần ít nhất 4 ký tự.'); return; }
    try {
      await api('users', { method: 'POST', body: JSON.stringify({ username: uname, full_name: fullName, role, password: pw }) });
      closeDialog('user-dialog');
      toast(`Đã tạo tài khoản @${uname} (${fullName}).`, 'success');
      await refresh();
    } catch (err) {
      toast(err.message || 'Không thể tạo tài khoản.', 'error');
    }
  } else {
    if (!fullName) { flagInvalid(form.elements.full_name, 'Vui lòng nhập họ và tên hiển thị.'); return; }
    if (pw && pw.length < 4) { flagInvalid(form.elements.password, 'Mật khẩu mới cần ít nhất 4 ký tự.'); return; }
    try {
      await api(`users/${editId}`, { method: 'PUT', body: JSON.stringify({ full_name: fullName, role, password: pw }) });
      if (Number(editId) === state.user.id) {
        state.user.full_name = fullName;
        state.user.role = role;
        showAppShell();
      }
      closeDialog('user-dialog');
      toast(`Đã cập nhật tài khoản ${fullName}.`, 'success');
      await refresh();
    } catch (err) {
      toast(err.message || 'Không thể cập nhật tài khoản.', 'error');
    }
  }
};

async function removeUser(id) {
  const u = state.users.find(x => x.id === id);
  if (!u) return;
  const ok = await askConfirm({
    title: 'Khóa / Xóa tài khoản?',
    message: `Bạn có chắc muốn xóa tài khoản "${u.full_name}" (@${u.username}) khỏi danh sách hoạt động không?`,
    confirmText: 'Xóa tài khoản'
  });
  if (!ok) return;
  try {
    await api(`users/${id}`, { method: 'DELETE' });
    toast(`Đã xóa tài khoản @${u.username}.`, 'info');
    await refresh();
  } catch (err) {
    toast(err.message || 'Không thể xóa tài khoản.', 'error');
  }
}

function openPasswordModal() {
  const form = $('#password-form');
  form.reset();
  clearFormErrors(form);
  $('#password-dialog').showModal();
  promoteToastLayer();
}

$('#password-form').onsubmit = async e => {
  e.preventDefault();
  const form = e.currentTarget;
  const old_password = form.elements.old_password.value;
  const new_password = form.elements.new_password.value.trim();
  if (!old_password) { flagInvalid(form.elements.old_password, 'Vui lòng nhập mật khẩu hiện tại.'); return; }
  if (new_password.length < 4) { flagInvalid(form.elements.new_password, 'Mật khẩu mới cần ít nhất 4 ký tự.'); return; }
  try {
    await api('auth/password', { method: 'PUT', body: JSON.stringify({ old_password, new_password }) });
    closeDialog('password-dialog');
    toast('Đã cập nhật mật khẩu mới thành công.', 'success');
  } catch (err) {
    toast(err.message || 'Không thể đổi mật khẩu.', 'error');
  }
};

async function removeClass(id) {
  const cls = state.classes.find(c => c.id === id);
  if (!cls) return;
  const ok = await askConfirm({
    title: 'Xóa lớp học?',
    message: `Bạn có chắc muốn xóa lớp "${cls.name}" khỏi danh sách lớp đang hoạt động không?`,
    confirmText: 'Xóa lớp học'
  });
  if (!ok) return;
  await api(`classes/${id}`, { method: 'DELETE' });
  if (state.currentClassId === id) state.currentClassId = null;
  toast(`Đã xóa lớp "${cls.name}".`, 'info', 'Đã cập nhật lớp học');
  await refresh();
}

async function removeStudent(id) {
  const st = state.students.find(s => s.id === id);
  if (!st) return;
  const ok = await askConfirm({
    title: 'Xóa học sinh khỏi lớp?',
    message: `Bạn có chắc muốn xóa học sinh "${st.name}" khỏi danh sách đang theo học không?`,
    confirmText: 'Xóa học sinh'
  });
  if (!ok) return;
  await api(`students/${id}`, { method: 'DELETE' });
  toast(`Đã xóa ${st.name} khỏi danh sách lớp.`, 'info', 'Đã cập nhật danh sách');
  await refresh();
}

async function removeSession(id) {
  const ses = findSessionById(id);
  if (!ses) return;
  const ok = await askConfirm({
    title: 'Xóa buổi học?',
    message: `Bạn có chắc muốn xóa "${ses.title}" (${ses.class_name}) và toàn bộ dữ liệu điểm danh của buổi này không?`,
    confirmText: 'Xóa buổi học'
  });
  if (!ok) return;
  await api(`sessions/${id}`, { method: 'DELETE' });
  toast(`Đã xóa buổi học "${ses.title}".`, 'info', 'Đã cập nhật lịch tháng');
  await refresh();
}

$('#today').textContent = new Date().toLocaleDateString('vi-VN', {
  weekday: 'short',
  day: 'numeric',
  month: 'long'
});

async function bootApp() {
  if (!state.token) {
    showAuthScreen();
    return;
  }
  try {
    state.user = await api('auth/me');
    showAppShell();
    await refresh();
  } catch {
    showAuthScreen();
  }
}

bootApp();
