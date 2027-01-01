//! A hidden top-level window receives shell callbacks. Only the main loop owns UI state.
use super::{Action, Controller, Health, Outcome, Status, TRAY, icon::Icon, menu};
use std::{
    io, ptr,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell as shell, WindowsAndMessaging as win},
    },
    core::w,
};

const CLICK: u32 = win::WM_APP + 1;
const SHOW: u32 = win::WM_APP + 2;
const RESET: u32 = win::WM_APP + 3;
const KEY_SELECT: u32 = shell::NIN_SELECT | 1;
static TASKBAR: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn messages(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let taskbar = TASKBAR.load(Ordering::Relaxed);
    // SAFETY: Windows invokes this procedure on the owning thread with the current message.
    unsafe {
        match msg {
            CLICK => {
                if matches!(
                    l as u32 & 0xffff,
                    shell::NIN_SELECT | KEY_SELECT | win::WM_CONTEXTMENU
                ) {
                    win::PostMessageW(hwnd, SHOW, 0, 0);
                }
            }
            win::WM_DESTROY => win::PostQuitMessage(0),
            _ if msg == taskbar && taskbar != 0 => {
                win::PostMessageW(hwnd, RESET, 0, 0);
            }
            _ => return win::DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

struct Tray {
    hwnd: HWND,
    icon: Option<Icon>,
    caption: String,
    health: Health,
}

impl Tray {
    fn create() -> io::Result<Self> {
        // SAFETY: the class name has static lifetime, and the procedure holds no Rust pointers.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class = win::WNDCLASSW {
                hInstance: instance,
                lpszClassName: w!("MotherGardenTray"),
                lpfnWndProc: Some(messages),
                ..Default::default()
            };
            if win::RegisterClassW(&class) == 0 {
                return Err(io::Error::last_os_error());
            }
            TASKBAR.store(
                win::RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            win::CreateWindowExW(
                win::WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!("M.O.T.H.E.R"),
                win::WS_POPUP,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let tray = Self {
            hwnd,
            icon: None,
            caption: String::new(),
            health: Health::Starting,
        };
        // SAFETY: the window is live on this thread and WM_TIMER needs no callback.
        if unsafe { win::SetTimer(hwnd, 1, 2000, None) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(tray)
    }

    fn data(&self) -> shell::NOTIFYICONDATAW {
        shell::NOTIFYICONDATAW {
            cbSize: size_of::<shell::NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    fn notify(&self, op: u32, data: &shell::NOTIFYICONDATAW) -> bool {
        // SAFETY: all pointers refer to live objects. The shell copies the structure.
        unsafe { shell::Shell_NotifyIconW(op, data) != 0 }
    }

    fn refresh(&mut self, status: Status, busy: Option<&str>) -> io::Result<()> {
        let label = busy.unwrap_or(status.health.label());
        let mut caption = format!("M.O.T.H.E.R · {label}");
        if let Some(tunnel) = status.tunnel {
            caption.push('\n');
            caption.push_str(tunnel);
        }
        let health = if busy.is_some() {
            Health::Starting
        } else {
            status.health
        };
        if self.icon.is_some() && self.caption == caption && self.health == health {
            return Ok(());
        }
        let icon = Icon::new(health)?;
        let mut tip = [0; 128];
        for (dst, ch) in tip[..127].iter_mut().zip(caption.encode_utf16()) {
            *dst = ch;
        }
        let mut data = self.data();
        data.hIcon = icon.0;
        data.uFlags = shell::NIF_ICON | shell::NIF_TIP | shell::NIF_MESSAGE | shell::NIF_SHOWTIP;
        data.uCallbackMessage = CLICK;
        data.szTip = tip;
        if self.icon.is_none() || !self.notify(shell::NIM_MODIFY, &data) {
            if !self.notify(shell::NIM_ADD, &data) && !self.notify(shell::NIM_MODIFY, &data) {
                // The shell may not be ready at sign-in. Retry on the next timer tick.
                self.icon = None;
                return Ok(());
            }
            data.Anonymous.uVersion = shell::NOTIFYICON_VERSION_4;
            self.notify(shell::NIM_SETVERSION, &data);
        }
        self.caption = caption;
        self.icon = Some(icon);
        self.health = health;
        Ok(())
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.notify(shell::NIM_DELETE, &self.data());
        // SAFETY: we own the window and its timer on the current thread.
        unsafe {
            win::KillTimer(self.hwnd, 1);
            win::DestroyWindow(self.hwnd);
        }
    }
}

enum Next {
    Wait,
    Run(Action),
    Exit,
}

struct Work {
    label: &'static str,
    automatic: bool,
    task: JoinHandle<io::Result<Outcome>>,
}

impl Work {
    fn start(c: &Arc<Controller>, action: Action) -> io::Result<Self> {
        let label = match action {
            Action::Open => "Opening Garden…",
            Action::Review => "Opening inbox…",
            Action::Resume => "Starting up…",
            Action::Pause => "Pausing…",
            Action::Check => "Checking GitHub…",
            Action::Download(_) => "Downloading update…",
            Action::Update(_) => "Installing update…",
            Action::Recover => "Restoring recovery…",
        };
        let automatic = matches!(action, Action::Recover);
        let c = Arc::clone(c);
        let task = thread::Builder::new().spawn(move || c.perform(action))?;
        Ok(Self {
            label,
            automatic,
            task,
        })
    }

    fn finish(self, hwnd: HWND, c: &Controller) -> Next {
        let result = self
            .task
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("The tray operation was interrupted.")));
        match result {
            Err(error) if !self.automatic => menu::error(hwnd, &error.to_string()),
            Ok(Outcome::Current(text)) => menu::info(hwnd, text),
            Ok(Outcome::Available(release, relation)) => {
                if menu::accept(hwnd, &release, relation) {
                    return Next::Run(Action::Download(release));
                }
            }
            Ok(Outcome::Updated(path)) => {
                menu::info(
                    hwnd,
                    &format!(
                        "The update is installed and the Garden is running.\n\nPrevious build saved in\n{}",
                        path.display()
                    ),
                );
                if c.app
                    .command(&c.app.dir.join(TRAY))
                    .args([c.mode.argument(), "--handoff"])
                    .spawn()
                    .is_ok()
                {
                    return Next::Exit;
                }
                menu::error(
                    hwnd,
                    "The new tray could not start. This tray will stay open.",
                );
            }
            _ => {}
        }
        Next::Wait
    }
}

pub(super) fn run(controller: Controller) -> io::Result<()> {
    let c = Arc::new(controller);
    let mut tray = Tray::create()?;
    let hwnd = tray.hwnd;
    let mut work: Option<Work> = None;
    let mut next_retry = Instant::now();
    loop {
        if work.as_ref().is_some_and(|w| w.task.is_finished())
            && let Some(done) = work.take()
        {
            match done.finish(hwnd, &c) {
                Next::Wait => {}
                Next::Run(action) => work = Some(Work::start(&c, action)?),
                Next::Exit => return Ok(()),
            }
        }
        let status = c.status().unwrap_or(Status {
            health: Health::Stalled,
            tunnel: None,
            rearm: false,
        });
        if status.rearm && work.is_none() && Instant::now() >= next_retry {
            next_retry = Instant::now() + Duration::from_secs(30);
            work = Work::start(&c, Action::Recover).ok();
        }
        let busy = work.as_ref().map(|w| w.label);
        tray.refresh(status, busy)?;
        let mut msg = win::MSG::default();
        // SAFETY: the loop owns a writable MSG and pumps messages for this thread only.
        match unsafe { win::GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Ok(()),
            _ => {}
        }
        match msg.message {
            SHOW => {
                let choice = menu::show(hwnd, c.mode, status, busy);
                if !matches!(choice, Ok(menu::Choice::Run(_))) {
                    tray.notify(shell::NIM_SETFOCUS, &tray.data());
                }
                match choice {
                    Ok(menu::Choice::Exit) => return Ok(()),
                    Ok(menu::Choice::Run(action)) if work.is_none() => {
                        match Work::start(&c, action) {
                            Ok(job) => work = Some(job),
                            Err(error) => menu::error(hwnd, &error.to_string()),
                        }
                    }
                    Err(error) => menu::error(hwnd, &error.to_string()),
                    _ => {}
                }
            }
            RESET => tray.icon = None,
            win::WM_TIMER => {}
            win::WM_CLOSE if work.is_some() => {}
            _ => {
                // SAFETY: GetMessageW returned a valid message for dispatch on this thread.
                unsafe {
                    win::TranslateMessage(&msg);
                    win::DispatchMessageW(&msg);
                }
            }
        }
    }
}
