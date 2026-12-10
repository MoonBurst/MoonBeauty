    use super::{label_moonbeauty_from_cmdline, render_gpu_key};

    #[test]
    fn labels_moonbeauty_roles_from_cmdline() {
        assert_eq!(
            label_moonbeauty_from_cmdline("moonbeauty", b"/bin/moonbeauty\0"),
            "moonbeauty (bar)"
        );
        assert_eq!(
            label_moonbeauty_from_cmdline("moonbeauty", b"/bin/moonbeauty\0--notif-surface\0"),
            "moonbeauty (notifs)"
        );
        assert_eq!(
            label_moonbeauty_from_cmdline("moonbeauty", b"/bin/moonbeauty\0--tray-context-menu\0"),
            "moonbeauty (tray)"
        );
        assert_eq!(
            label_moonbeauty_from_cmdline("moonbeauty", b"/bin/moonbeauty\0--audio-daemon\0"),
            "moonbeauty (music)"
        );
        assert_eq!(
            label_moonbeauty_from_cmdline("firefox", b"/usr/bin/firefox\0"),
            "firefox"
        );
    }

    #[test]
    fn render_gpu_key_is_lowercase_hex_without_prefix() {
        assert_eq!(render_gpu_key("0x1002", "0x744C"), "1002:744c");
        assert_eq!(render_gpu_key("0x000a", "0x0a10"), "000a:0a10");
    }
