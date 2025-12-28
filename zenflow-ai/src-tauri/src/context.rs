//! Context detection engine for Windows
//! Uses Windows UI Automation API to detect the context of mouse clicks

use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::ProcessStatus::GetModuleBaseNameW;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Represents the type of application detected
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum AppType {
    Editor,
    Browser,
    Office,
    Terminal,
    Unknown,
}

/// Represents the type of UI control detected
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ControlType {
    Edit,
    Document,
    PasswordBox,
    ComboBox,
    Button,
    Link,
    Text,
    Group,
    Pane,
    Unknown,
}

/// Context information for a click event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClickContext {
    pub x: i32,
    pub y: i32,
    pub process_name: String,
    pub window_title: String,
    pub app_type: AppType,
    pub control_type: ControlType,
    pub is_input_field: bool,
}

/// Application recognition mapping
fn detect_app_type(process_name: &str) -> AppType {
    let name = process_name.to_lowercase();
    match name.as_str() {
        // Editors
        "notepad.exe" | "notepad++.exe" | "code.exe" | "sublime_text.exe" | "atom.exe"
        | "vim.exe" | "gvim.exe" | "emacs.exe" => AppType::Editor,

        // Browsers
        "chrome.exe" | "msedge.exe" | "firefox.exe" | "opera.exe" | "brave.exe"
        | "vivaldi.exe" | "iexplore.exe" | "360se.exe" | "qqbrowser.exe" => AppType::Browser,

        // Office
        "winword.exe" | "excel.exe" | "powerpnt.exe" | "onenote.exe" | "outlook.exe"
        | "wps.exe" | "et.exe" | "wpp.exe" => AppType::Office,

        // Terminal
        "cmd.exe" | "powershell.exe" | "pwsh.exe" | "windowsterminal.exe"
        | "conhost.exe" | "alacritty.exe" | "wezterm-gui.exe" => AppType::Terminal,

        _ => AppType::Unknown,
    }
}

/// Get the process name of the foreground window
pub fn get_foreground_process_name() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut process_id: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut process_id));

        if process_id == 0 {
            return None;
        }

        let process_handle = OpenProcess(
            PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
            false,
            process_id,
        )
        .ok()?;

        let mut buffer = [0u16; 260];
        let handle: HANDLE = process_handle.into();
        let len = GetModuleBaseNameW(handle, None, &mut buffer);

        if len == 0 {
            return None;
        }

        let name = OsString::from_wide(&buffer[..len as usize]);
        name.into_string().ok()
    }
}

/// Get click context using UI Automation
pub fn get_click_context(x: i32, y: i32) -> ClickContext {
    let process_name = get_foreground_process_name().unwrap_or_else(|| "Unknown".to_string());
    let app_type = detect_app_type(&process_name);

    // Try to get UI element at point using uiautomation
    let (control_type, is_input_field) = get_element_at_point(x, y);

    ClickContext {
        x,
        y,
        process_name,
        window_title: String::new(),
        app_type,
        control_type,
        is_input_field,
    }
}

/// Get UI element information at a specific point using UI Automation
fn get_element_at_point(x: i32, y: i32) -> (ControlType, bool) {
    use uiautomation::UIAutomation;
    use uiautomation::types::Point;
    use uiautomation::controls::ControlType as UiaControlType;

    let automation = match UIAutomation::new() {
        Ok(a) => a,
        Err(_) => return (ControlType::Unknown, false),
    };

    let point = Point::new(x, y);
    let element = match automation.element_from_point(point) {
        Ok(e) => e,
        Err(_) => return (ControlType::Unknown, false),
    };

    // Get control type
    let uia_control_type = match element.get_control_type() {
        Ok(ct) => ct,
        Err(_) => return (ControlType::Unknown, false),
    };
    
    // Map uiautomation ControlType to our enum
    let control_type = match uia_control_type {
        UiaControlType::Edit => ControlType::Edit,
        UiaControlType::Document => ControlType::Document,
        UiaControlType::ComboBox => ControlType::ComboBox,
        UiaControlType::Button => ControlType::Button,
        UiaControlType::Hyperlink => ControlType::Link,
        UiaControlType::Text => ControlType::Text,
        UiaControlType::Group => ControlType::Group,
        UiaControlType::Pane => ControlType::Pane,
        _ => ControlType::Unknown,
    };

    // Check if it's an input field - refine to avoid accidental pops on browsers
    let is_input_field = match control_type {
        ControlType::Edit | ControlType::PasswordBox | ControlType::ComboBox => true,
        ControlType::Document | ControlType::Group | ControlType::Pane => {
            // For complex web inputs (like YouTube chat), they often appear as Group/Pane/Document
            let process_name = get_foreground_process_name().unwrap_or_default().to_lowercase();
            let is_browser = process_name.contains("chrome") || 
                            process_name.contains("msedge") || 
                            process_name.contains("firefox") || 
                            process_name.contains("browser");
            
            let is_editor = process_name.contains("word") || 
                            process_name.contains("code") || 
                            process_name.contains("notepad") ||
                            process_name.contains("wps") || 
                            process_name.contains("wpp") || 
                            process_name.contains("et");

            // Check focusability as a strong hint for editable web elements
            let is_focusable = element.is_keyboard_focusable().unwrap_or(false);

            (is_browser && is_focusable) || is_editor
        },
        _ => false,
    };

    (control_type, is_input_field)
}
