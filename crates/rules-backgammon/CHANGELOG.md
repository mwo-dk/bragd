# Changelog of rules-backgammon

Its own version, apart from Bragd's. Each release is a pull request of its own ([Shared crates](https://github.com/mwo-dk/bragd/blob/master/docs/reference/shared-crates.md#releasing-a-crate)). Changes not yet published are under *Unreleased*.

## Unreleased

## 0.2.1 (2026-12-26)

- A position with a bar and borne-off count that add past 255 for one side is refused instead of wrapping round to a valid total.

## 0.2.0 (2026-12-23)

- **Breaking.** `CubeError::MustTake`: a beavered cube must be taken. `CubeError` and `PlayError` are `#[non_exhaustive]`, so a later error is an addition.

## 0.1.0 (2026-12-11)

- The first version.
