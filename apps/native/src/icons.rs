//! The app's line icons (24 units, 1.7 stroke), the mock's own paths.

use rune::Icon;

macro_rules! line {
    ($($name:ident = $d:literal;)*) => {$(
        pub static $name: Icon = Icon {
            name: concat!("wisp-", stringify!($name)),
            view: 24.0,
            body: concat!(r#"<path d=""#, $d, r#"" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#),
        };
    )*};
}

line! {
    APP = "M4 5h16v14H4zM4 9h16M7 7h.01M9.500 7h.01";
    PLAY = "M8 5.500v13l10.500-6.500z";
    PICTURE = "M4 5h16v14H4zM4 16l4.500-4.500 4 4 2.500-2.500 5 5M15.500 9h.01";
    GLOBE = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM4 12h16M12 4c2.500 2.200 3.500 5 3.500 8s-1 5.800-3.500 8c-2.500-2.200-3.500-5-3.500-8s1-5.800 3.500-8z";
    FILE = "M7 3.500h7l4 4v13H7zM14 3.500v4h4";
    SHELL = "M5 7l5 5-5 5M12 18h7";
    STUFF = "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8";
    EDIT = "M4 20h4L19 9l-4-4L4 16zM13 7l4 4";
    CREW = "M9 5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM2.5 20c.4-3.6 3-5.5 6.500-5.500s6.100 1.900 6.500 5.500M15.500 5.300a3.300 3.300 0 0 1 0 6.400M18 14.900c2 .7 3.200 2.500 3.500 5.100";
    LATER = "M6 4h12v16l-6-4.500L6 20z";
    HOME = "M4 11l8-7 8 7v9h-5v-6H9v6H4z";
    SEARCH = "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5";
    MORE = "M5.500 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200zM12 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200zM18.500 11.400a.6.6 0 1 0 0 1.200.6.6 0 0 0 0-1.200z";
    CLOCK = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4.5l3 2";
    GEAR = "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4";
    PC = "M5 5h14v10H5zM2.500 19h19";
    SHIELD = "M12 3.500l7 2.500v6c0 4-3 7-7 8.500-4-1.500-7-4.500-7-8.500V6z";
    BACK = "M14.5 5l-7 7 7 7";
    CHEV = "M9 6l6 6-6 6";
    X = "M6 6l12 12M18 6L6 18";
    UP = "M12 19V5M6 11l6-6 6 6";
    MENU = "M4 7h16M4 12h16M4 17h16";
    SUN = "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6L17 7M7 17l-1.4 1.4";
    CHECK = "M5 12.5l4.5 4.5L19 7.5";
    STOP = "M7 7h10v10H7z";
    PLUS = "M12 5v14M5 12h14";
    GOAL = "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z";
    SIDE = "M4 5h16v14H4zM14.5 5v14";
    NAV = "M4 5h16v14H4zM9.5 5v14";
    CLIP = "M18 11l-6.500 6.500a3.700 3.700 0 0 1-5.200-5.200L13 5.500a2.500 2.500 0 0 1 3.500 3.500L10 15.500";
    CLOUD = "M7 18a4 4 0 0 1-.500-8 6 6 0 0 1 11.500 1.500A3.300 3.300 0 0 1 17.500 18z";
    HAND = "M12 3.500v6M12 9.500L6 15M12 9.500l6 5.500M6 15v5M18 15v5M12 9.500V20";
    BRANCH = "M7 4v16M7 14c0-4 10-2 10-8M17 4v2";
    PEN = "M12 3l7 7-4 8-9 3 3-9 8-4M6 21l6-6";
    WIDE = "M3 5h18v11H3zM9 20h6";
    GROW = "M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7";
    SHRINK = "M20 10h-6V4M14 10l6-6M4 14h6v6M10 14l-6 6";
    PHONE = "M8 3h8v18H8zM11 18h2";
    RING = "M12 2.5a9.5 9.5 0 1 1-9.5 9.5";
    AGAIN = "M19 12a7 7 0 1 1-2.200-5.100M19 4v4h-4";
    LINES = "M5 7h14M5 12h9M5 17h11";
    OPEN = "M13 5h6v6M19 5l-9 9M11 5H5v14h14v-6";
    STAR = "M12 4l2.500 5.200 5.700.700-4.200 3.900 1.100 5.700L12 16.700 6.900 19.500 8 13.800 3.800 9.900 9.500 9.200z";
    GOOD = "M8 11v9H4.500v-9zM8 11l3.500-7.500c1.700 0 2.500 1 2.500 2.500v3.500h4.500a2 2 0 0 1 2 2.300l-1.100 6.500a2 2 0 0 1-2 1.700H8";
    POOR = "M16 13V4h3.500v9zM16 13l-3.500 7.500c-1.700 0-2.500-1-2.500-2.500v-3.500H5.500a2 2 0 0 1-2-2.300l1.100-6.500a2 2 0 0 1 2-1.700H16";
    COPY = "M9 9h11v11H9zM5 15H4V4h11v1";
    FOLDER = "M4 6h6l2 2h8v10H4z";
}

pub static STARRED: Icon = Icon {
    name: "wisp-STARRED",
    view: 24.0,
    body: r#"<path d="M12 4l2.500 5.200 5.700.700-4.200 3.900 1.100 5.700L12 16.700 6.900 19.500 8 13.800 3.800 9.900 9.500 9.200z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" fill="currentColor"/>"#,
};
