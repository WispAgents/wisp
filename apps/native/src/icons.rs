//! The app's line icons (24 units, 1.7 stroke), the mock's own paths.

use rune::Icon;

macro_rules! line {
    ($($name:ident = $d:literal;)*) => {$(
        pub static $name: Icon = Icon {
            name: concat!("wisp-", stringify!($name)),
            view: 24.0,
            body: concat!(r#"<path d=""#, $d, r#"" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#),
        };
    )*
        /// One by its name, as a plugin says it: `clock`.
        #[must_use]
        pub fn named(name: &str) -> Option<&'static Icon> {
            let all: &[(&str, &'static Icon)] = &[$((stringify!($name), &$name)),*];
            all.iter().find(|i| i.0.eq_ignore_ascii_case(name)).map(|i| i.1)
        }
    };
}

line! {
    ANSWER = "M4 5h16v11h-8l-4.500 3.500V16H4zM8 9h8M8 12.300h5";
    BELL = "M6 16.500V11a6 6 0 0 1 12 0v5.500l1.500 1.500h-15zM10 20.500h4";
    SPARK = "M12 3.500l2 6.500 6.500 2-6.500 2-2 6.500-2-6.500-6.500-2 6.500-2z";
    CHIP = "M7 7h10v10H7zM10 3.500V7M14 3.500V7M10 17v3.500M14 17v3.500M3.500 10H7M3.500 14H7M17 10h3.500M17 14h3.500";
    DISK = "M5 6.500c0-1.700 3.100-2.500 7-2.500s7 .800 7 2.500-3.100 2.500-7 2.500-7-.800-7-2.500zM5 6.500v11c0 1.700 3.100 2.500 7 2.500s7-.800 7-2.500v-11M5 12c0 1.700 3.100 2.500 7 2.500s7-.800 7-2.500";
    GAUGE = "M4.500 17.500a8.500 8.500 0 1 1 15 0M12 14l4-4.500";
    BULB = "M9 17.500h6M10 20.500h4M8.500 14.500a5.500 5.500 0 1 1 7 0l-.5 3h-6z";
    BOARD = "M4.500 4.500h4v15h-4zM10.500 4.500h4v9h-4zM16.500 4.500h4v12h-4z";
    GRIP = "M9.500 6h.01M9.500 12h.01M9.500 18h.01M14.500 6h.01M14.500 12h.01M14.500 18h.01";
    SPLIT = "M7 4v11h5M7 8h5M15 12l3 3-3 3M12 15h6M15 5l3 3-3 3M12 8h6";
    CLEARER = "M5 19L15.500 8.500M14 4.500v3M19.500 10h-3M18.500 5.500l-2 2M9 4.500v2M8 5.500h2";
    LIST = "M9 6h11M9 12h11M9 18h11M4.500 6h.01M4.500 12h.01M4.500 18h.01";
    TREE = "M7 4v16M7 9h6a4 4 0 0 0 4-4M7 15h6a4 4 0 0 1 4 4";
    PLUG = "M9 3.500v5M15 3.500v5M6.500 8.500h11v3.500a5.500 5.500 0 0 1-11 0zM12 17.500v3";
    MAIL = "M4 6h16v12.500H4zM4 7l8 6 8-6";
    PIECE = "M4 8h4.500a2.200 2.200 0 1 1 4.400 0H17v4a2.200 2.200 0 1 1 0 4.400V20H4z";
    KEYS = "M3.500 6.500h17v11h-17zM7 10h.01M10.400 10h.01M13.800 10h.01M17 10h.01M8.500 14h7";
    APP = "M4 5h16v14H4zM4 9h16M7 7h.01M9.500 7h.01";
    PLAY = "M8 5.500v13l10.500-6.500z";
    PICTURE = "M4 5h16v14H4zM4 16l4.500-4.500 4 4 2.500-2.500 5 5M15.500 9h.01";
    GLOBE = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM4 12h16M12 4c2.500 2.200 3.500 5 3.500 8s-1 5.800-3.500 8c-2.500-2.200-3.500-5-3.500-8s1-5.800 3.500-8z";
    FILE = "M7 3.500h7l4 4v13H7zM14 3.500v4h4";
    SHELL = "M5 7l5 5-5 5M12 18h7";
    STUFF = "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8";
    EDIT = "M4 20h4L19 9l-4-4L4 16zM13 7l4 4";
    CREW = "M9 5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM2.5 20c.4-3.6 3-5.5 6.500-5.500s6.100 1.900 6.500 5.500M15.500 5.300a3.300 3.300 0 0 1 0 6.400M18 14.900c2 .7 3.200 2.500 3.500 5.100";
    SOUND = "M4 9.500v5h3.500L12 18.500v-13L7.500 9.500zM15.500 9a4.200 4.200 0 0 1 0 6M18 6.500a7.700 7.700 0 0 1 0 11";
    MUTED = "M4 9.500v5h3.500L12 18.500v-13L7.500 9.500zM16 9.500l5 5M21 9.500l-5 5";
    PERSON = "M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM4.500 20.500c.6-4 3.600-6 7.500-6s6.900 2 7.500 6";
    LATER = "M6 4h12v16l-6-4.500L6 20z";
    HOME = "M4 11l8-7 8 7v9h-5v-6H9v6H4z";
    SEARCH = "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5";
    MORE = "M5.500 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200zM12 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200zM18.500 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200z";
    CLOCK = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.5l3 2";
    PAINT = "M12 3.500a8.500 8.500 0 1 0 0 17c1.700 0 2-1.400 1.300-2.400-.8-1.200 0-2.600 1.600-2.600h2a3.600 3.600 0 0 0 3.600-3.600c0-4.700-3.900-8.400-8.500-8.400zM7.800 12.200v.01M9.800 8.200v.01M14.400 7.900v.01";
    GEAR = "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4";
    ALERT = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.500M12 15.800h.01";
    PC = "M5 5h14v10H5zM2.500 19h19";
    PC_OFF = "M5 5h14v10H5zM2.500 19h19M4 3l16 18";
    SHIELD = "M12 3.500l7 2.500v6c0 4-3 7-7 8.500-4-1.500-7-4.500-7-8.500V6z";
    BACK = "M14.5 5l-7 7 7 7";
    CHEV = "M9 6l6 6-6 6";
    NEXT = "M9.500 5l7 7-7 7";
    SWIPE = "M8.500 7.500L4 12l4.500 4.500M15.500 7.500L20 12l-4.500 4.500";
    X = "M6 6l12 12M18 6L6 18";
    UP = "M12 19V5M6 11l6-6 6 6";
    DOWN = "M12 5v14M6 13l6 6 6-6";
    MENU = "M4 7h16M4 12h16M4 17h16";
    SUN = "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4";
    PIN = "M8.500 4h7l-1 6 3.500 3.500H6L9.500 10zM12 13.500V20";
    SETTLED = "M4 14v5.500h16V14M8 9.500l3 3 6-7.500";
    CHECK = "M5 12.5l4.5 4.5L19 7.5";
    MIC = "M12 4a2.700 2.700 0 0 1 2.700 2.700v4.600a2.700 2.700 0 0 1-5.400 0V6.700A2.700 2.700 0 0 1 12 4zM6.500 11.300a5.500 5.500 0 0 0 11 0M12 16.800V20";
    CALL = "M6.200 4.500h3l1.500 4-2 1.500a11 11 0 0 0 5.300 5.300l1.500-2 4 1.500v3a1.700 1.700 0 0 1-1.900 1.700A15 15 0 0 1 4.500 6.400a1.700 1.700 0 0 1 1.700-1.900z";
    MIC_OFF = "M12 4a2.700 2.700 0 0 1 2.700 2.700v4.600a2.700 2.700 0 0 1-5.400 0V6.700A2.700 2.700 0 0 1 12 4zM6.500 11.300a5.500 5.500 0 0 0 11 0M12 16.800V20M4.500 4.500l15 15";
    STOP = "M7 7h10v10H7z";
    PAUSE = "M9 6v12M15 6v12";
    VOICE = "M4.500 9.500v5h3l4.500 4v-13l-4.500 4zM15.500 9a4.200 4.200 0 0 1 0 6M18 6.500a7.800 7.800 0 0 1 0 11";
    PLUS = "M12 5v14M5 12h14";
    MINUS = "M5 12h14";
    GOAL = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z";
    SIDE = "M4 5h16v14H4zM14.5 5v14";
    NAV = "M4 5h16v14H4zM9.5 5v14";
    PHOTO = "M4 5h16v14H4zM4 16.500l4.500-4.500 3.500 3.500 3-3 5 5M15 8.200a1 1 0 1 0 0 2 1 1 0 0 0 0-2z";
    CAMERA = "M4 7.500h3.500L9 5h6l1.500 2.500H20V19H4zM12 9.500a3.300 3.300 0 1 0 0 6.600 3.300 3.300 0 0 0 0-6.600z";
    CLIP = "M18 11l-6.500 6.500a3.700 3.700 0 0 1-5.200-5.200L13 5.500a2.500 2.500 0 0 1 3.500 3.500L10 15.500";
    CLOUD = "M7 18a4 4 0 0 1-.500-8 6 6 0 0 1 11.500 1.500A3.300 3.300 0 0 1 17.500 18z";
    HAND = "M12 3.500v6M12 9.500L6 15M12 9.500l6 5.500M6 15v5M18 15v5M12 9.500V20";
    BRANCH = "M7 4v16M7 14c0-4 10-2 10-8M17 4v2";
    PEN = "M12 3l7 7-4 8-9 3 3-9 8-4M6 21l6-6";
    WIDE = "M3 5h18v11H3zM9 20h6";
    GROW = "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7";
    SHRINK = "M20 10h-6V4M14 10l6-6M4 14h6v6M10 14l-6 6";
    LIFT = "M20 9V5H4v13h6M13 13h8v6h-8z";
    PHONE = "M8 3h8v18H8zM11 18h2";
    KEY = "M8.500 11.500a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM11.400 12.600L19.500 4.500M16 8l3 3";
    BOX = "M4 8.500h16V19H4zM4 8.500L6.500 5h11L20 8.500M10 12.500h4";
    LOCK = "M5.500 11h13v9h-13zM8.500 11V8a3.500 3.500 0 0 1 7 0v3";
    BOLT = "M13 3.500L5.500 13.500H12L11 20.500l7.500-10H12z";
    AGAIN = "M19 12a7 7 0 1 1-2.200-5.100M19 4v4h-4";
    LINES = "M5 7h14M5 12h9M5 17h11";
    OPEN = "M13 5h6v6M19 5l-9 9M11 5H5v14h14v-6";
    PLACE = "M12 21s7-6.2 7-11.5a7 7 0 0 0-14 0C5 14.800 12 21 12 21zM12 12a2.500 2.500 0 1 0 0-5 2.500 2.500 0 0 0 0 5z";
    STAR = "M12 4l2.500 5.200 5.700.700-4.200 3.900 1.100 5.700L12 16.700 6.900 19.500 8 13.800 3.800 9.900 9.500 9.200z";
    GOOD = "M8 11v9H4.500v-9zM8 11l3.500-7.500c1.700 0 2.500 1 2.500 2.500v3.500h4.500a2 2 0 0 1 2 2.300l-1.100 6.500a2 2 0 0 1-2 1.700H8";
    POOR = "M16 13V4h3.500v9zM16 13l-3.500 7.500c-1.700 0-2.500-1-2.500-2.500v-3.500H5.500a2 2 0 0 1-2-2.300l1.100-6.500a2 2 0 0 1 2-1.700H16";
    POINTER = "M5 4l14.500 6-6.300 2.300L10.700 19z";
    AREA = "M4 8V4h4M12 4h.01M16 4h4v4M20 12v.01M20 16v4h-4M12 20h.01M8 20H4v-4M4 12v.01";
    DRAW = "M4 17c3-9 7-12 8-9s-5 8-2 9 5-6 7-5 0 4 3 3";
    SHOT = "M4 8h3.500L9 5.500h6L16.500 8H20v11H4zM12 10.500a3 3 0 1 0 0 6 3 3 0 0 0 0-6z";
    TURN = "M20 10V8a3 3 0 0 0-3-3h-5M14.500 2.500L12 5l2.500 2.500M4 11h11v9H4z";
    COPY = "M9 9h11v11H9zM5 15H4V4h11v1";
    FOLDER = "M4 6h6l2 2h8v10H4z";
}

pub static STARRED: Icon = Icon {
    name: "wisp-STARRED",
    view: 24.0,
    body: r#"<path d="M12 4l2.500 5.200 5.700.700-4.200 3.900 1.100 5.700L12 16.700 6.900 19.500 8 13.800 3.800 9.900 9.500 9.200z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" fill="currentColor"/>"#,
};

/// wisp's own hand: the w with its orb, as it's drawn everywhere else (`apps/native/web/public/favicon.svg`, without its tile).
#[must_use]
pub fn mark() -> &'static Icon {
    static MARK: std::sync::LazyLock<Icon> = std::sync::LazyLock::new(|| Icon::svg("wisp-mark", include_str!("../assets/mark.svg")));
    &MARK
}

#[cfg(test)]
mod tests {
    /// The names a plugin's button may give (the kernel's box-icons.json) are icons the app has.
    #[test]
    fn every_icon_a_plugin_may_name_is_here() {
        let all: Vec<String> = serde_json::from_str(include_str!("../../../crates/wisp-kernel/src/box-icons.json")).unwrap_or_default();
        assert!(all.len() > 40);
        for name in &all {
            assert!(super::named(name).is_some(), "{name}");
        }
    }
}
