//! Everything of Denkink that does not depend on the window it is in: the drawing and its files, the tools, what
//! others change, and the way to them. The apps for the Mac, Linux, Windows and Android are
//! built on it.
//!
//! `agents`: agents can be called and sit at a table here. Without it, there is only the table of somebody else.
//! `trial`: for tests, somebody who uses a board like a person does.

#[cfg(feature = "agents")]
pub mod agents;
pub mod around;
pub mod bent;
pub mod board;
pub mod body;
pub mod brand;
pub mod busy;
pub mod change;
pub mod contacts;
#[cfg(feature = "agents")]
pub mod crew;
pub mod crowd;
pub mod cursor;
pub mod cut;
pub mod desk;
pub mod doc;
pub mod face;
pub mod file;
pub mod font;
pub mod gallery;
pub mod icons;
pub mod input;
pub mod kept;
mod letters;
pub mod library;
pub mod link;
pub mod logo;
#[cfg(feature = "agents")]
pub mod mcp;
#[cfg(target_os = "android")]
mod media;
pub mod merge;
mod middle;
pub mod opens;
pub mod people;
pub mod photo;
pub mod picture;
pub mod presence;
pub mod previews;
pub mod pull;
pub mod qr;
pub mod region;
pub mod script;
pub mod search;
pub mod select;
pub mod session;
pub mod settings;
pub mod shapes;
pub mod skin;
pub mod smooth;
pub mod soft;
pub mod store;
pub mod system;
pub mod talk;
pub mod thinking;
#[cfg(any(test, feature = "trial"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod trial;
pub mod vector;
#[cfg(feature = "agents")]
mod web;
pub mod wheel;
