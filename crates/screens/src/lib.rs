//! Whole screens in each kit: the showcase shows them, the tests pin what
//! they do each frame, and the benchmarks time them. One set, so what is
//! timed is what is looked at, but for the lists: they are only timed, for
//! what a screen costs as it grows. No rendering: the caller brings it, or
//! none.

pub mod neon;
pub mod pastel;
