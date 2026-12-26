//! What an import into a Library will take, said before it starts: how many Games, the disk
//! they take and a range of time. Worked out from counts and sizes only, so a test proves it
//! without a clock.

use bragd_gamefiles::Progress;

/// Disk a Library takes for one chess Game of about 80 plies, about half of it the Game's
/// positions: their keys in its row and the index of them (`docs/knowledge/libraries.md`).
pub const BYTES_PER_GAME: u64 = 4_200;

/// Disk a big import into a bigger Library also takes in the Library while it runs, for one
/// such Game: its chain hashes from ply 10 on, 8 bytes each, waiting for the end
/// (`chains_waiting`). Freed at the end, inside the file, for the Games added next to reuse.
pub const WAITING_BYTES_PER_GAME: u64 = 600;

/// Disk the end of such an import takes in SQLite's temporary folder, for one such Game: its
/// chain hashes sorted, some 16 bytes each with the Game's id, 70 of them for 80 plies. Gone
/// once the import ends.
pub const SORT_BYTES_PER_GAME: u64 = 1_200;

/// Bytes of PGN for one Game, headers and moves: the guess while none of the file is read yet.
pub const PGN_BYTES_PER_GAME: u64 = 1_000;

/// Microseconds an import takes a Game: as measured on a busy desktop (a million Games in 25
/// minutes, 13.5 million in some six hours), and twice that for a slower machine or disk.
pub const MICROS_PER_GAME: (u64, u64) = (1_500, 3_000);

/// An import of more Games than this asks first; so does one the disk has no room for.
pub const ASK_ABOVE: u64 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    pub games: u64,
    /// The file is read to its end: `games` is its count, not an estimate.
    pub exact: bool,
    /// Disk the Library grows by at most; Games it holds already add nothing.
    pub bytes: u64,
    /// Disk the import takes at most in SQLite's temporary folder, at its end, and gives back.
    pub temp: u64,
    /// Seconds the import takes, the quicker and the slower end.
    pub seconds: (u64, u64),
    /// Bytes free on the disk that holds the Library, where the system says.
    pub free: Option<u64>,
}

impl Estimate {
    /// From how far the file is read: its count once read to its end; meanwhile the Games read
    /// so far scaled up by the share of the file they came from. SCID and ChessBase have records
    /// of one length, so that scaling is near exact for them; for PGN it is an estimate.
    pub fn of(p: &Progress, free: Option<u64>) -> Estimate {
        let exact = p.done && !p.capped;
        let games = if exact {
            p.games as u64
        } else if p.read > 0 {
            ((p.games as u128 * p.size as u128 / p.read as u128) as u64).max(p.games as u64)
        } else {
            p.size / PGN_BYTES_PER_GAME
        };
        Estimate {
            games,
            exact,
            bytes: games.saturating_mul(BYTES_PER_GAME + WAITING_BYTES_PER_GAME),
            temp: games.saturating_mul(SORT_BYTES_PER_GAME),
            seconds: (games.saturating_mul(MICROS_PER_GAME.0) / 1_000_000, games.saturating_mul(MICROS_PER_GAME.1) / 1_000_000),
            free,
        }
    }

    /// The disk holding the Library has less room than the import may take, its end's sort in
    /// the temporary folder counted too: on a desktop of one disk that is the same disk.
    pub fn short_of_space(&self) -> bool {
        self.free.is_some_and(|free| free < self.bytes.saturating_add(self.temp))
    }

    /// The import is big enough, or the disk tight enough, to ask before it starts.
    pub fn ask(&self) -> bool {
        self.games > ASK_ABOVE || self.short_of_space()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(games: usize, read: u64, size: u64, done: bool) -> Progress {
        Progress { games, done, read, size, capped: false, error: None }
    }

    #[test]
    fn a_file_read_to_its_end_gives_its_count() {
        let e = Estimate::of(&read(1_000_000, 900_000_000, 900_000_000, true), None);
        assert_eq!((e.games, e.exact, e.bytes), (1_000_000, true, 4_800_000_000));
        assert_eq!(e.temp, 1_200_000_000);
        // The measured million in 25 minutes is the quick end.
        assert_eq!(e.seconds, (1_500, 3_000));
        assert!(e.ask());
    }

    #[test]
    fn a_file_still_being_read_is_scaled_up_from_what_is_read() {
        let e = Estimate::of(&read(5_000, 1_000_000, 4_000_000, false), None);
        assert_eq!((e.games, e.exact), (20_000, false));
        assert!(!e.ask(), "20,000 Games start at once");
        // A quarter read is never less than what was read.
        assert_eq!(Estimate::of(&read(7, 1, 1, false), None).games, 7);
    }

    #[test]
    fn a_file_not_yet_read_is_guessed_from_its_size() {
        let e = Estimate::of(&read(0, 0, 13_500_000_000, false), None);
        assert_eq!((e.games, e.exact), (13_500_000, false));
        // LumbrasGigaBase: some 65 GB at most, and six hours or more.
        assert_eq!(e.bytes, 64_800_000_000);
        assert_eq!(e.seconds, (20_250, 40_500));
    }

    #[test]
    fn a_full_disk_asks_even_for_a_small_import() {
        let small = read(1_000, 1, 1, true);
        assert!(!Estimate::of(&small, Some(6_000_000)).short_of_space());
        let tight = Estimate::of(&small, Some(5_999_999));
        assert!(tight.short_of_space() && tight.ask());
        assert!(!Estimate::of(&small, None).ask(), "a system that does not say is not short");
    }

    #[test]
    fn a_listing_stopped_at_its_limit_is_not_the_count() {
        let p = Progress { capped: true, ..read(100, 50, 200, true) };
        assert_eq!((Estimate::of(&p, None).games, Estimate::of(&p, None).exact), (400, false));
    }
}
