//! Linux input backend helpers.
//!
//! Wayland-friendly path prefers `ydotool` (uinput). X11 fallback uses
//! `xdotool` (XTest). Clipboard prefers `wl-copy`/`wl-paste`, then `xclip`.

use anyhow::{Context, Result};
use std::io::Write;
use std::process::{Command, Stdio};

use crate::input::{KeyCode, Modifiers, MouseButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxInputBackend {
    UInput,
    XTest,
    Unavailable,
}

pub fn preferred_backend() -> LinuxInputBackend {
    if command_exists("ydotool") {
        LinuxInputBackend::UInput
    } else if command_exists("xdotool") {
        LinuxInputBackend::XTest
    } else {
        LinuxInputBackend::Unavailable
    }
}

pub fn move_mouse(x: i32, y: i32, relative: bool) -> Result<()> {
    match preferred_backend() {
        LinuxInputBackend::UInput => {
            if relative {
                run(
                    "ydotool",
                    &["mousemove", "-x", &x.to_string(), "-y", &y.to_string()],
                )
            } else {
                run("ydotool", &["mousemove", &x.to_string(), &y.to_string()])
            }
        }
        LinuxInputBackend::XTest => {
            if relative {
                run(
                    "xdotool",
                    &["mousemove_relative", "--", &x.to_string(), &y.to_string()],
                )
            } else {
                run("xdotool", &["mousemove", &x.to_string(), &y.to_string()])
            }
        }
        LinuxInputBackend::Unavailable => anyhow::bail!(
            "Linux input unavailable: install ydotool for uinput or xdotool for XTest"
        ),
    }
}

pub fn mouse_button(button: MouseButton, down: bool) -> Result<()> {
    let button = linux_button(button);
    match preferred_backend() {
        LinuxInputBackend::UInput => {
            let event = if down { "mousedown" } else { "mouseup" };
            run("ydotool", &[event, &button.to_string()])
        }
        LinuxInputBackend::XTest => {
            let event = if down { "mousedown" } else { "mouseup" };
            run("xdotool", &[event, &button.to_string()])
        }
        LinuxInputBackend::Unavailable => anyhow::bail!(
            "Linux input unavailable: install ydotool for uinput or xdotool for XTest"
        ),
    }
}

pub fn scroll(delta_x: i32, delta_y: i32) -> Result<()> {
    for _ in 0..delta_y.unsigned_abs().min(50) {
        let button = if delta_y > 0 {
            MouseButton::X1
        } else {
            MouseButton::X2
        };
        mouse_button(button, true)?;
        mouse_button(button, false)?;
    }
    if delta_x != 0 {
        tracing::debug!("horizontal scroll ignored by Linux helper: {delta_x}");
    }
    Ok(())
}

pub fn key(key: KeyCode, modifiers: Modifiers, down: bool) -> Result<()> {
    let combo = linux_key_combo(key, modifiers);
    match preferred_backend() {
        LinuxInputBackend::UInput => {
            let action = if down { "key" } else { "key" };
            run("ydotool", &[action, &combo])
        }
        LinuxInputBackend::XTest => {
            let action = if down { "keydown" } else { "keyup" };
            run("xdotool", &[action, &combo])
        }
        LinuxInputBackend::Unavailable => anyhow::bail!(
            "Linux input unavailable: install ydotool for uinput or xdotool for XTest"
        ),
    }
}

pub fn type_text(text: &str) -> Result<()> {
    if command_exists("wtype") {
        return run("wtype", &[text]);
    }
    if command_exists("xdotool") {
        return run("xdotool", &["type", "--", text]);
    }
    set_clipboard(text)?;
    key(
        KeyCode::V,
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        true,
    )
}

pub fn set_clipboard(text: &str) -> Result<()> {
    if command_exists("wl-copy") {
        return write_stdin("wl-copy", &[], text);
    }
    if command_exists("xclip") {
        return write_stdin("xclip", &["-selection", "clipboard"], text);
    }
    anyhow::bail!("Linux clipboard unavailable: install wl-clipboard or xclip")
}

pub fn get_clipboard() -> Result<String> {
    if command_exists("wl-paste") {
        return read_stdout("wl-paste", &["--no-newline"]);
    }
    if command_exists("xclip") {
        return read_stdout("xclip", &["-selection", "clipboard", "-out"]);
    }
    anyhow::bail!("Linux clipboard unavailable: install wl-clipboard or xclip")
}

fn linux_button(button: MouseButton) -> u8 {
    match button {
        MouseButton::Left => 1,
        MouseButton::Middle => 2,
        MouseButton::Right => 3,
        MouseButton::X1 => 4,
        MouseButton::X2 => 5,
    }
}

fn linux_key_combo(key: KeyCode, modifiers: Modifiers) -> String {
    let mut parts = Vec::new();
    if modifiers.ctrl {
        parts.push("ctrl");
    }
    if modifiers.alt {
        parts.push("alt");
    }
    if modifiers.shift {
        parts.push("shift");
    }
    if modifiers.meta {
        parts.push("super");
    }
    parts.push(linux_key_name(key));
    parts.join("+")
}

fn linux_key_name(key: KeyCode) -> &'static str {
    match key {
        KeyCode::A => "a",
        KeyCode::B => "b",
        KeyCode::C => "c",
        KeyCode::D => "d",
        KeyCode::E => "e",
        KeyCode::F => "f",
        KeyCode::G => "g",
        KeyCode::H => "h",
        KeyCode::I => "i",
        KeyCode::J => "j",
        KeyCode::K => "k",
        KeyCode::L => "l",
        KeyCode::M => "m",
        KeyCode::N => "n",
        KeyCode::O => "o",
        KeyCode::P => "p",
        KeyCode::Q => "q",
        KeyCode::R => "r",
        KeyCode::S => "s",
        KeyCode::T => "t",
        KeyCode::U => "u",
        KeyCode::V => "v",
        KeyCode::W => "w",
        KeyCode::X => "x",
        KeyCode::Y => "y",
        KeyCode::Z => "z",
        KeyCode::Enter => "Return",
        KeyCode::Escape => "Escape",
        KeyCode::Tab => "Tab",
        KeyCode::Space => "space",
        KeyCode::Backspace => "BackSpace",
        KeyCode::Delete => "Delete",
        KeyCode::Up => "Up",
        KeyCode::Down => "Down",
        KeyCode::Left => "Left",
        KeyCode::Right => "Right",
        _ => "space",
    }
}

fn command_exists(name: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {name} >/dev/null 2>&1"))
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn run(cmd: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(cmd)
        .args(args)
        .status()
        .with_context(|| cmd.to_string())?;
    if !status.success() {
        anyhow::bail!("{cmd} exited with {status}");
    }
    Ok(())
}

fn write_stdin(cmd: &str, args: &[&str], text: &str) -> Result<()> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .with_context(|| cmd.to_string())?;
    child
        .stdin
        .as_mut()
        .context("open stdin")?
        .write_all(text.as_bytes())?;
    let status = child.wait()?;
    if !status.success() {
        anyhow::bail!("{cmd} exited with {status}");
    }
    Ok(())
}

fn read_stdout(cmd: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(cmd)
        .args(args)
        .output()
        .with_context(|| cmd.to_string())?;
    if !output.status.success() {
        anyhow::bail!("{cmd} exited with {}", output.status);
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_mapping_matches_x11() {
        assert_eq!(linux_button(MouseButton::Left), 1);
        assert_eq!(linux_button(MouseButton::Right), 3);
    }

    #[test]
    fn key_combo_includes_modifiers() {
        assert_eq!(
            linux_key_combo(
                KeyCode::V,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Modifiers::default()
                }
            ),
            "ctrl+shift+v"
        );
    }
}
