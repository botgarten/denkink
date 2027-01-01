//! The pictures on the buttons.

use rune::Icon;

pub static SELECT: Icon = Icon::svg(
    "denkink-select",
    r#"<svg viewBox="0 0 20 20"><path d="M10 3.5c4 0 7 2.2 7 5.2s-3 5.3-7 5.3-7-2.3-7-5.3 3-5.2 7-5.2z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-dasharray="2.6 2.6"/><path d="M6.6 13.6c-1.4.6-1.9 1.6-1.2 2.4.6.7 1.900.7 2.6.4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
pub static HAND: Icon = Icon::svg(
    "denkink-hand",
    r#"<svg viewBox="0 0 20 20"><path d="M7 11V5.200A1.150 1.150 0 0 1 9.300 5.200V9.500M9.300 9V3.900A1.150 1.150 0 0 1 11.600 3.900V9.500M11.600 9.200V4.900A1.150 1.150 0 0 1 13.900 4.900V10M13.900 9.500V7A1.100 1.100 0 0 1 16.100 7V11.800C16.100 14.900 14.200 17 11.300 17C9 17 7.700 16.200 6.600 14.400L4 10.700A1.150 1.150 0 0 1 5.900 9.400L7 10.800" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PEOPLE: Icon = Icon::svg(
    "denkink-people",
    r#"<svg viewBox="0 0 20 20"><path d="M7.500 4A2.700 2.700 0 1 1 7.500 9.400A2.700 2.700 0 1 1 7.500 4M2.500 16C2.500 13.300 4.700 11.800 7.500 11.800S12.500 13.300 12.500 16M13 4.300A2.500 2.500 0 0 1 13 9.100M14.600 12.200C16.400 12.800 17.500 14.100 17.500 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static MIC: Icon = Icon::svg(
    "denkink-mic",
    r#"<svg viewBox="0 0 20 20"><path d="M10 3A2.500 2.500 0 0 1 12.500 5.500V9.500A2.500 2.500 0 0 1 7.500 9.500V5.500A2.500 2.500 0 0 1 10 3M5 9.500A5 5 0 0 0 15 9.500M10 14.500V17" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static MIC_OFF: Icon = Icon::svg(
    "denkink-mic-off",
    r#"<svg viewBox="0 0 20 20"><path d="M12.500 8V5.500A2.500 2.500 0 0 0 7.700 4.500M7.500 8V9.500A2.500 2.500 0 0 0 11.300 11.600M5 9.500A5 5 0 0 0 13.300 13.300M15 9.500A5 5 0 0 1 14.600 11.400M10 14.500V17M4 3.500L16.500 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static ERASER: Icon = Icon::svg(
    "denkink-eraser",
    r#"<svg viewBox="0 0 20 20"><path d="M8 16L3.800 11.800A1.400 1.400 0 0 1 3.800 9.800L9.800 3.800A1.400 1.400 0 0 1 11.800 3.800L16.200 8.200A1.400 1.400 0 0 1 16.200 10.200L10.400 16H8M7 6.600L13.400 13M10.400 16H16.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static UNDO: Icon = Icon::svg(
    "denkink-undo",
    r#"<svg viewBox="0 0 20 20"><path d="M7 4.500L3.500 8L7 11.500M3.500 8H11.500A4 4 0 0 1 11.500 16H8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);

pub static REDO: Icon = Icon::svg(
    "denkink-redo",
    r#"<svg viewBox="0 0 20 20"><path d="M13 4.500L16.500 8L13 11.500M16.500 8H8.500A4 4 0 0 0 8.500 16H12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static MORE: Icon = Icon::svg(
    "denkink-more",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 10h.01M10 10h.01M15.500 10h.01" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/></svg>"#,
);
pub static THINNER: Icon = Icon::svg(
    "denkink-thinner",
    r#"<svg viewBox="0 0 20 20"><path d="M5 10H15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
pub static THICKER: Icon = Icon::svg(
    "denkink-thicker",
    r#"<svg viewBox="0 0 20 20"><path d="M5 10H15M10 5V15" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
);
pub static COPY: Icon = Icon::svg(
    "denkink-copy",
    r#"<svg viewBox="0 0 20 20"><path d="M8.500 7H15A1.500 1.500 0 0 1 16.500 8.500V15A1.500 1.500 0 0 1 15 16.500H8.500A1.500 1.500 0 0 1 7 15V8.500A1.500 1.500 0 0 1 8.500 7M4.500 13A1 1 0 0 1 3.500 12V5A1.500 1.500 0 0 1 5 3.500H12A1 1 0 0 1 13 4.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static DELETE: Icon = Icon::svg(
    "denkink-delete",
    r#"<svg viewBox="0 0 20 20"><path d="M4 6H16M8 6V4H12V6M5.500 6L6.200 16H13.800L14.500 6M8.500 9V13M11.500 9V13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static TEXT: Icon = Icon::svg(
    "denkink-text",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 6V4H15.500V6M10 4V16M7.500 16H12.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static CARD: Icon = Icon::svg(
    "denkink-card",
    r#"<svg viewBox="0 0 20 20"><path d="M3.500 4.500H16.500V15.500H3.500ZM6.500 8.200H11.500M6.500 11.800H13.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// The forms of a text: none.
pub static STRAIGHT: Icon = Icon::svg(
    "denkink-straight",
    r#"<svg viewBox="0 0 20 20"><path d="M3 13.500H17M8 5.500H12M10 5.500V10.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// By the dots on its line.
pub static FREE: Icon = Icon::svg(
    "denkink-free",
    r#"<svg viewBox="0 0 20 20"><path d="M3 14C5 7 8 7 10 11S15 14 17 7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><circle cx="3" cy="14" r="2" fill="currentColor"/><circle cx="10" cy="11" r="2" fill="currentColor"/><circle cx="17" cy="7" r="2" fill="currentColor"/></svg>"#,
);
/// Along an arc, and so on.
pub static ARC: Icon = Icon::svg(
    "denkink-arc",
    r#"<svg viewBox="0 0 20 20"><path d="M3 15C4.500 8 15.500 8 17 15M8 2.500H12M10 2.500V6.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// A wave.
pub static WAVE: Icon = Icon::svg(
    "denkink-wave",
    r#"<svg viewBox="0 0 20 20"><path d="M2.500 13C5 9 7.500 9 10 13S15 17 17.500 13M8 3.500H12M10 3.500V8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// All around.
pub static CIRCLE: Icon = Icon::svg(
    "denkink-text-circle",
    r#"<svg viewBox="0 0 20 20"><path d="M10 7A5.200 5.200 0 1 1 9.990 7M8.300 1.800H11.700M10 1.800V4.800" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// Into the depth.
pub static SPIRAL: Icon = Icon::svg(
    "denkink-spiral",
    r#"<svg viewBox="0 0 20 20"><path d="M10 10.500C10 9.500 11.500 9.500 11.800 10.700C12 12.500 9.800 13.200 8.500 12.200C6.500 10.500 7.500 7.300 10.300 7C13.800 6.800 15.500 10.500 14.300 13.200C12.500 17 7.300 17.200 4.900 13.800C2.300 9.500 4.800 3.800 10 3.300C13 3.100 15.500 4.300 17 6.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// Along the line that is chosen with it.
pub static ALONG: Icon = Icon::svg(
    "denkink-along",
    r#"<svg viewBox="0 0 20 20"><path d="M2.500 16C7 17 7 9.500 11 9.500S14.500 12 17.500 9M4 5H8M6 5V9.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// A balloon with a question.
pub static ASK: Icon = Icon::svg(
    "denkink-ask",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 4H14.500A2 2 0 0 1 16.500 6V12A2 2 0 0 1 14.500 14H9.500L6 17V14H5.500A2 2 0 0 1 3.500 12V6A2 2 0 0 1 5.500 4ZM8.300 7.600C8.300 5.700 11.700 5.700 11.700 7.700C11.700 8.900 10 8.900 10 10M10 11.700h.01" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static ARROW: Icon = Icon::svg(
    "denkink-arrow",
    r#"<svg viewBox="0 0 20 20"><path d="M4 16L16 4M8.500 4H16V11.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static DASHED: Icon = Icon::svg(
    "denkink-dashed",
    r#"<svg viewBox="0 0 20 20"><path d="M4 16L5.500 14.500M8 12L10 10M12.500 7.500L16 4M8.500 4H16V11.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PICTURE: Icon = Icon::svg(
    "denkink-picture",
    r#"<svg viewBox="0 0 20 20"><path d="M5 4H15A1.500 1.500 0 0 1 16.500 5.500V14.500A1.500 1.500 0 0 1 15 16H5A1.500 1.500 0 0 1 3.500 14.500V5.500A1.500 1.500 0 0 1 5 4M3.500 13.500L7.500 9.500L11 13L13 11L16.500 14.500M12.900 7.600L13 7.600" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PHOTO: Icon = Icon::svg(
    "denkink-photo",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 6H6.500L8 4H12L13.500 6H15.500A1.500 1.500 0 0 1 17 7.500V14A1.500 1.500 0 0 1 15.500 15.500H4.500A1.500 1.500 0 0 1 3 14V7.500A1.500 1.500 0 0 1 4.500 6M10 7.800A2.700 2.700 0 1 1 9.990 7.800" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PEN: Icon = Icon::svg(
    "denkink-pen",
    r#"<svg viewBox="0 0 20 20"><path d="M4 16L5 12.500L13.500 4L16 6.500L7.500 15L4 16M12 5.500L14.500 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static MARKER: Icon = Icon::svg(
    "denkink-marker",
    r#"<svg viewBox="0 0 20 20"><path d="M7 11L13 3.500L16.500 6.500L10 13M7 11L10 13L8.500 15H5.500L7 11M3.500 17H16.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PRESSURE: Icon = Icon::svg(
    "denkink-pressure",
    r#"<svg viewBox="0 0 20 20"><path d="M3 10C6 9.200 14 6 17 5.500M3 10C6 10.800 14 14 17 14.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PIPETTE: Icon = Icon::svg(
    "denkink-pipette",
    r#"<svg viewBox="0 0 20 20"><path d="M4 16L4.500 13.500L11 7L13 9L6.500 15.500L4 16M10 6L14 10M12 5L14 3.500L16.500 6L15 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static GROUP: Icon = Icon::svg(
    "denkink-group",
    r#"<svg viewBox="0 0 20 20"><path d="M4 7V4H7M13 4H16V7M16 13V16H13M7 16H4V13M7 7H11V11H7ZM9.500 13H13V9.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static UNGROUP: Icon = Icon::svg(
    "denkink-ungroup",
    r#"<svg viewBox="0 0 20 20"><path d="M4 4H10V10H4ZM12.500 8H16V16H8V12.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static FRONT: Icon = Icon::svg(
    "denkink-front",
    r#"<svg viewBox="0 0 20 20"><path d="M4 4H11V11H4ZM13.500 8.500H16V16H8.500V13.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static BACK: Icon = Icon::svg(
    "denkink-back",
    r#"<svg viewBox="0 0 20 20"><path d="M9 9H16V16H9ZM11.500 6V4H4V11.500H6.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static LOCK: Icon = Icon::svg(
    "denkink-lock",
    r#"<svg viewBox="0 0 20 20"><path d="M5 9H15V16H5ZM7 9V6.500A3 3 0 0 1 13 6.500V9" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static UNLOCK: Icon = Icon::svg(
    "denkink-unlock",
    r#"<svg viewBox="0 0 20 20"><path d="M5 9H15V16H5ZM7 9V6A3 3 0 0 1 12.800 5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static EYE: Icon = Icon::svg(
    "denkink-eye",
    r#"<svg viewBox="0 0 20 20"><path d="M2.500 10C5 6 15 6 17.500 10C15 14 5 14 2.500 10M10 8.200A1.800 1.800 0 1 0 10 11.800A1.800 1.800 0 1 0 10 8.200" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static HIDDEN: Icon = Icon::svg(
    "denkink-hidden",
    r#"<svg viewBox="0 0 20 20"><path d="M2.500 9C5 13 15 13 17.500 9M10 12V14.500M5.500 11L4 13M14.500 11L16 13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PLUS: Icon = Icon::svg(
    "denkink-plus",
    r#"<svg viewBox="0 0 20 20"><path d="M10 4.500V15.500M4.500 10H15.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static UP: Icon = Icon::svg(
    "denkink-up",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 12L10 7.500L14.500 12" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static DOWN: Icon = Icon::svg(
    "denkink-down",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 8L10 12.500L14.500 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static INTO: Icon = Icon::svg(
    "denkink-into",
    r#"<svg viewBox="0 0 20 20"><path d="M10 3.500V11.500M6.500 8.500L10 12L13.500 8.500M4 12.500V16H16V12.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static NEXT: Icon = Icon::svg(
    "denkink-next",
    r#"<svg viewBox="0 0 20 20"><path d="M8 5.500L12.500 10L8 14.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static BEFORE: Icon = Icon::svg(
    "denkink-before",
    r#"<svg viewBox="0 0 20 20"><path d="M12 5.500L7.500 10L12 14.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// Into the depth, and out of it.
pub static DEEPER: Icon = Icon::svg(
    "denkink-deeper",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 4.500L8.500 8.500M8.500 5.500V8.500H5.500M15.500 15.500L11.500 11.500M11.500 14.500V11.500H14.500M15.500 4.500L11.500 8.500M11.500 5.500V8.500H14.500M4.500 15.500L8.500 11.500M8.500 14.500V11.500H5.500" fill="none" stroke="currentColor" stroke-width="1.400" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static FARTHER: Icon = Icon::svg(
    "denkink-farther",
    r#"<svg viewBox="0 0 20 20"><path d="M8 8L4 4M4 7V4H7M12 12L16 16M16 13V16H13M12 8L16 4M16 7V4H13M8 12L4 16M4 13V16H7" fill="none" stroke="currentColor" stroke-width="1.400" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static DONE: Icon = Icon::svg(
    "denkink-done",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 10.500L8.500 14.500L15.500 6" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static CLOSE: Icon = Icon::svg(
    "denkink-close",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 5.500L14.500 14.500M14.500 5.500L5.500 14.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static WHOLE: Icon = Icon::svg(
    "denkink-whole",
    r#"<svg viewBox="0 0 20 20"><path d="M4 13C7 4 11 18 16 7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PARTS: Icon = Icon::svg(
    "denkink-parts",
    r#"<svg viewBox="0 0 20 20"><path d="M3.500 13.500C4.500 10.500 5.500 9 7 9.500M12.500 11C14 11.500 15.500 9.500 16.500 7" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// Every color there is.
pub static COLORS: Icon = Icon::svg(
    "denkink-colors",
    r##"<svg viewBox="0 0 20 20"><path d="M10 3.500A6.500 6.500 0 0 1 15.600 6.750" fill="none" stroke="#ff8a1e" stroke-width="3"/><path d="M15.600 6.750A6.500 6.500 0 0 1 15.600 13.250" fill="none" stroke="#ffd021" stroke-width="3"/><path d="M15.600 13.250A6.500 6.500 0 0 1 10 16.500" fill="none" stroke="#18c077" stroke-width="3"/><path d="M10 16.500A6.500 6.500 0 0 1 4.400 13.250" fill="none" stroke="#2676ff" stroke-width="3"/><path d="M4.400 13.250A6.500 6.500 0 0 1 4.400 6.750" fill="none" stroke="#8a4bff" stroke-width="3"/><path d="M4.400 6.750A6.500 6.500 0 0 1 10 3.500" fill="none" stroke="#ff4d94" stroke-width="3"/></svg>"##,
);
/// The camera of this computer.
pub static CAMERA: Icon = Icon::svg(
    "denkink-camera",
    r#"<svg viewBox="0 0 20 20"><path d="M4.500 5.500H11A1.500 1.500 0 0 1 12.500 7V13A1.500 1.500 0 0 1 11 14.500H4.500A1.500 1.500 0 0 1 3 13V7A1.500 1.500 0 0 1 4.500 5.500M12.500 9L17 6.500V13.500L12.500 11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static CAMERA_OFF: Icon = Icon::svg(
    "denkink-camera-off",
    r#"<svg viewBox="0 0 20 20"><path d="M8 5.500H11A1.500 1.500 0 0 1 12.500 7V9L17 6.500V13.500L14.500 12.100M12.200 13.900A1.500 1.500 0 0 1 11 14.500H4.500A1.500 1.500 0 0 1 3 13V7A1.500 1.500 0 0 1 4.300 5.500M3.500 3.500L16.500 16.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static SEARCH: Icon = Icon::svg(
    "denkink-search",
    r#"<svg viewBox="0 0 20 20"><path d="M9 3.800A5.200 5.200 0 1 1 9 14.200A5.200 5.200 0 1 1 9 3.800M12.800 12.800L16.500 16.500" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static PLACE: Icon = Icon::svg(
    "denkink-place",
    r#"<svg viewBox="0 0 20 20"><path d="M10 17C7 13.500 5 11.200 5 8.500A5 5 0 0 1 15 8.500C15 11.200 13 13.500 10 17M10 6.800A1.700 1.700 0 1 1 10 10.200A1.700 1.700 0 1 1 10 6.800" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static LAYERS: Icon = Icon::svg(
    "denkink-layers",
    r#"<svg viewBox="0 0 20 20"><path d="M10 3.500L16.500 7L10 10.500L3.500 7ZM4 10.300L10 13.500L16 10.300M4 13.300L10 16.500L16 13.300" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static DRAWING: Icon = Icon::svg(
    "denkink-drawing",
    r#"<svg viewBox="0 0 20 20"><path d="M5.500 3.500H14.500A1.500 1.500 0 0 1 16 5V15A1.500 1.500 0 0 1 14.500 16.500H5.500A1.500 1.500 0 0 1 4 15V5A1.500 1.500 0 0 1 5.500 3.500M7 11.500C8.500 7 9.500 7 10 10S11.500 12.500 13 8.500" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static GLOW: Icon = Icon::svg(
    "denkink-glow",
    r#"<svg viewBox="0 0 20 20"><path d="M10 7A3 3 0 1 1 10 13A3 3 0 1 1 10 7M10 2.800V4M10 16V17.200M2.800 10H4M16 10H17.200M4.900 4.900L5.700 5.700M14.300 14.300L15.100 15.100M4.900 15.100L5.700 14.300M14.300 5.700L15.100 4.900" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
/// What is inside of a shape.
pub static EMPTY: Icon = Icon::svg(
    "denkink-empty",
    r#"<svg viewBox="0 0 20 20"><path d="M6 4H14A2 2 0 0 1 16 6V14A2 2 0 0 1 14 16H6A2 2 0 0 1 4 14V6A2 2 0 0 1 6 4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static FILL: Icon = Icon::svg(
    "denkink-fill",
    r#"<svg viewBox="0 0 20 20"><path d="M6 4H14A2 2 0 0 1 16 6V14A2 2 0 0 1 14 16H6A2 2 0 0 1 4 14V6A2 2 0 0 1 6 4Z" fill="currentColor" fill-opacity="0.32" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
pub static HATCH: Icon = Icon::svg(
    "denkink-hatch",
    r#"<svg viewBox="0 0 20 20"><path d="M6 4H14A2 2 0 0 1 16 6V14A2 2 0 0 1 14 16H6A2 2 0 0 1 4 14V6A2 2 0 0 1 6 4M4.500 9L9 4.500M4.500 14L14 4.500M7 15.500L15.500 7M12 15.500L15.500 12" fill="none" stroke="currentColor" stroke-width="1.300" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);

pub static GRID: Icon = Icon::svg(
    "denkink-grid",
    r#"<svg viewBox="0 0 20 20"><path d="M4 3.500H7.500A.5 .5 0 0 1 8 4V7.500A.5 .5 0 0 1 7.500 8H4A.5 .5 0 0 1 3.500 7.500V4A.5 .5 0 0 1 4 3.500zM12.500 3.500H16A.5 .5 0 0 1 16.500 4V7.500A.5 .5 0 0 1 16 8H12.500A.5 .5 0 0 1 12 7.500V4A.5 .5 0 0 1 12.500 3.500zM4 12H7.500A.5 .5 0 0 1 8 12.500V16A.5 .5 0 0 1 7.500 16.500H4A.5 .5 0 0 1 3.500 16V12.500A.5 .5 0 0 1 4 12zM12.500 12H16A.5 .5 0 0 1 16.500 12.500V16A.5 .5 0 0 1 16 16.500H12.500A.5 .5 0 0 1 12 16V12.500A.5 .5 0 0 1 12.500 12z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>"#,
);

pub static FOLDER: Icon = Icon::svg(
    "denkink-folder",
    r#"<svg viewBox="0 0 20 20"><path d="M3 15V5.500A1.500 1.500 0 0 1 4.500 4H8L10 6H15.500A1.500 1.500 0 0 1 17 7.500V15A1.500 1.500 0 0 1 15.500 16.500H4.500A1.500 1.500 0 0 1 3 15z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>"#,
);

pub static SEND: Icon = Icon::svg(
    "denkink-send",
    r#"<svg viewBox="0 0 20 20"><path d="M10 12V3.500M6.500 6.500L10 3L13.500 6.500M4 11V15.500A1.500 1.500 0 0 0 5.500 17H14.500A1.500 1.500 0 0 0 16 15.500V11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
);
