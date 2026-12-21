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
    EDIT = "M4 20h4L19 9l-4-4L4 16zM13 7l4 4";
    CREW = "M9 5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM2.5 20c.4-3.6 3-5.5 6.500-5.500s6.100 1.900 6.500 5.500M15.500 5.300a3.300 3.300 0 0 1 0 6.400M18 14.900c2 .7 3.200 2.500 3.500 5.100";
    LATER = "M6 4h12v16l-6-4.500L6 20z";
    HOME = "M4 11l8-7 8 7v9h-5v-6H9v6H4z";
    SEARCH = "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5";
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
    RING = "M12 2.5a9.5 9.5 0 1 1-9.5 9.5";
    FOLDER = "M4 6h6l2 2h8v10H4z";
}
