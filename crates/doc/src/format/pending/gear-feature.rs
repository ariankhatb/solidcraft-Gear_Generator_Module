//! A design can hold a `gear` feature: a gear set (`set`: spur, pair, planetary…) whose values
//! (`module`, `teeth`, `face_width`, … and its bores, hub and `origin`) are expressions, built
//! again from them on every evaluation, with the bodies named by its `body_names`. Its `publish`
//! name makes it publish its derived values as parameters (`<publish>_center_distance`,
//! `<publish>_tip_diameter1`…) other expressions use. Older designs have no such feature (their
//! gears were written out as sketches and features), so nothing in them is rewritten. The last
//! release opens a design that has one with a warning about the newer format, keeps the feature
//! as raw data it cannot read and saves it back as it was (`crates/doc/src/newer_file.rs`);
//! expressions that use a published value fail there, since nothing publishes it.
