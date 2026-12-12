//! Native Windows dialogs for the prompts the shell owns: update availability
//! and the support log. No HTML, no webview, so a prompt still works when the
//! page is suspended or the window is destroyed.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::UI::Controls::{
    TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION,
    TDF_POSITION_RELATIVE_TO_WINDOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDNO, IDOK, IDYES, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_OKCANCEL,
    MB_SETFOREGROUND, MB_TOPMOST, MB_YESNOCANCEL, MESSAGEBOX_STYLE,
};

/// The answer to the update prompt. Closing the dialog counts as Later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Install,
    Later,
    Notes,
}

const UPDATE_NOW: i32 = 1000;
const LATER: i32 = 1001;
const VIEW_NOTES: i32 = 1002;

fn ask(title: &str, body: &str, style: MESSAGEBOX_STYLE) -> i32 {
    let title = HSTRING::from(title);
    let body = HSTRING::from(body);
    unsafe { MessageBoxW(None, &body, &title, style | MB_TOPMOST | MB_SETFOREGROUND) }
}

/// Update now, Later, or read the release notes. The three answers are real
/// buttons on a task dialog; a machine where that call fails falls back to the
/// message box so the update can still be offered.
pub fn ask_install_update(version: &str, notes: &str) -> Choice {
    let title = HSTRING::from("Muse update");
    let heading = HSTRING::from(format!("Muse {version} is ready to install"));
    let body = HSTRING::from(notes.trim().to_string());
    let labels = [
        HSTRING::from("Update now"),
        HSTRING::from("Later"),
        HSTRING::from("View release notes"),
    ];
    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: UPDATE_NOW,
            pszButtonText: PCWSTR(labels[0].as_ptr()),
        },
        TASKDIALOG_BUTTON {
            nButtonID: LATER,
            pszButtonText: PCWSTR(labels[1].as_ptr()),
        },
        TASKDIALOG_BUTTON {
            nButtonID: VIEW_NOTES,
            pszButtonText: PCWSTR(labels[2].as_ptr()),
        },
    ];

    let config = TASKDIALOGCONFIG {
        cbSize: std::mem::size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW,
        pszWindowTitle: PCWSTR(title.as_ptr()),
        pszMainInstruction: PCWSTR(heading.as_ptr()),
        pszContent: PCWSTR(body.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: UPDATE_NOW,
        ..Default::default()
    };

    let mut pressed = 0i32;
    let shown = unsafe {
        TaskDialogIndirect(
            &config,
            Some(&mut pressed as *mut i32),
            None::<*mut i32>,
            None::<*mut BOOL>,
        )
    };
    match shown {
        Ok(()) => match pressed {
            UPDATE_NOW => Choice::Install,
            VIEW_NOTES => Choice::Notes,
            _ => Choice::Later,
        },
        Err(error) => {
            log::warn!("the update dialog could not be shown: {error}");
            let text = format!("{heading}\n\n{}", body);
            match ask(
                "Muse update",
                &text,
                MB_YESNOCANCEL | MB_ICONINFORMATION,
            ) {
                answer if answer == IDYES => Choice::Install,
                answer if answer == IDNO => Choice::Later,
                _ => Choice::Notes,
            }
        }
    }
}

/// One line of information with an OK button.
pub fn tell(title: &str, body: &str) {
    let _ = ask(title, body, MB_OK | MB_ICONINFORMATION);
}

/// Offered when the webview process dies under the window.
pub fn ask_reload() -> bool {
    ask(
        "Muse",
        "The page stopped responding. Reload it now?",
        MB_OKCANCEL | MB_ICONWARNING,
    ) == IDOK
}
