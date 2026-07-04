use crate::input::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacInputBackend {
    CGEvent,
}

pub fn preferred_input_backend() -> MacInputBackend {
    MacInputBackend::CGEvent
}

pub fn accessibility_permission_message() -> &'static str {
    "Accessibility permission missing for Nexus Host. Enable it in System Settings > Privacy & Security > Accessibility."
}

pub fn cg_key_code(key: KeyCode) -> Option<u16> {
    match key {
        KeyCode::A => Some(0),
        KeyCode::S => Some(1),
        KeyCode::D => Some(2),
        KeyCode::F => Some(3),
        KeyCode::H => Some(4),
        KeyCode::G => Some(5),
        KeyCode::Z => Some(6),
        KeyCode::X => Some(7),
        KeyCode::C => Some(8),
        KeyCode::V => Some(9),
        KeyCode::B => Some(11),
        KeyCode::Q => Some(12),
        KeyCode::W => Some(13),
        KeyCode::E => Some(14),
        KeyCode::R => Some(15),
        KeyCode::Y => Some(16),
        KeyCode::T => Some(17),
        KeyCode::Num1 => Some(18),
        KeyCode::Num2 => Some(19),
        KeyCode::Num3 => Some(20),
        KeyCode::Num4 => Some(21),
        KeyCode::Num6 => Some(22),
        KeyCode::Num5 => Some(23),
        KeyCode::Equals => Some(24),
        KeyCode::Num9 => Some(25),
        KeyCode::Num7 => Some(26),
        KeyCode::Minus => Some(27),
        KeyCode::Num8 => Some(28),
        KeyCode::Num0 => Some(29),
        KeyCode::RightBracket => Some(30),
        KeyCode::O => Some(31),
        KeyCode::U => Some(32),
        KeyCode::LeftBracket => Some(33),
        KeyCode::I => Some(34),
        KeyCode::P => Some(35),
        KeyCode::Enter => Some(36),
        KeyCode::L => Some(37),
        KeyCode::J => Some(38),
        KeyCode::Quote => Some(39),
        KeyCode::K => Some(40),
        KeyCode::Semicolon => Some(41),
        KeyCode::Backslash => Some(42),
        KeyCode::Comma => Some(43),
        KeyCode::Slash => Some(44),
        KeyCode::N => Some(45),
        KeyCode::M => Some(46),
        KeyCode::Period => Some(47),
        KeyCode::Tab => Some(48),
        KeyCode::Space => Some(49),
        KeyCode::Grave => Some(50),
        KeyCode::Backspace => Some(51),
        KeyCode::Escape => Some(53),
        KeyCode::LeftMeta => Some(55),
        KeyCode::LeftShift => Some(56),
        KeyCode::CapsLock => Some(57),
        KeyCode::LeftAlt => Some(58),
        KeyCode::LeftCtrl => Some(59),
        KeyCode::RightShift => Some(60),
        KeyCode::RightAlt => Some(61),
        KeyCode::RightCtrl => Some(62),
        KeyCode::F1 => Some(122),
        KeyCode::F2 => Some(120),
        KeyCode::F3 => Some(99),
        KeyCode::F4 => Some(118),
        KeyCode::F5 => Some(96),
        KeyCode::F6 => Some(97),
        KeyCode::F7 => Some(98),
        KeyCode::F8 => Some(100),
        KeyCode::F9 => Some(101),
        KeyCode::F10 => Some(109),
        KeyCode::F11 => Some(103),
        KeyCode::F12 => Some(111),
        KeyCode::Home => Some(115),
        KeyCode::PageUp => Some(116),
        KeyCode::Delete => Some(117),
        KeyCode::End => Some(119),
        KeyCode::PageDown => Some(121),
        KeyCode::Left => Some(123),
        KeyCode::Right => Some(124),
        KeyCode::Down => Some(125),
        KeyCode::Up => Some(126),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_input_prefers_cgevent() {
        assert_eq!(preferred_input_backend(), MacInputBackend::CGEvent);
    }

    #[test]
    fn common_keys_have_cgevent_codes() {
        assert_eq!(cg_key_code(KeyCode::A), Some(0));
        assert_eq!(cg_key_code(KeyCode::Enter), Some(36));
        assert_eq!(cg_key_code(KeyCode::Left), Some(123));
    }

    #[test]
    fn accessibility_message_mentions_system_settings() {
        assert!(accessibility_permission_message().contains("Accessibility"));
        assert!(accessibility_permission_message().contains("System Settings"));
    }
}
