//! What reading a match file needs from the rules: its spellings of the bar and the tray, a
//! checker's two steps written as one, and a cube that is set up or out of play.

use rules_backgammon::{Cube, CubeError, Destination, Game, Layout, Origin, PlayError, Position, Roll, Side, Turn};

fn roll(a: u8, b: u8) -> Roll {
    Roll::new(a, b).unwrap()
}

#[test]
fn match_files_write_the_bar_as_25_and_the_tray_as_0() {
    let t = Turn::parse("25/20 6/0").unwrap();
    assert_eq!(t.plays()[0].from, Origin::Bar);
    assert_eq!(t.plays()[1].to, Destination::Off);
    assert_eq!(Turn::parse("25/20"), Turn::parse("bar/20"));
    assert_eq!(Turn::parse("6/0*"), None, "nothing is hit in the tray");
    assert_eq!(Turn::parse("0/5"), None, "nothing comes back from the tray");
    assert_eq!(Turn::parse("20/25"), None, "nothing moves onto the bar");
    assert_eq!(Turn::parse("26/20"), None);
}

#[test]
fn a_turn_as_written_is_the_legal_one_it_names() {
    let p = Position::starting();
    // As the engine spells it, in another order, and with the hit left out.
    let legal = p.turn_as_written(roll(3, 1), &Turn::parse("6/5 8/5").unwrap()).unwrap();
    assert_eq!(legal.placements(), Turn::parse("8/5 6/5").unwrap().placements());
    // One checker's two steps written as one: 13/6 for 6-1 is 13/7 7/6.
    let one = p.turn_as_written(roll(6, 1), &Turn::parse("13/6").unwrap()).unwrap();
    assert_eq!(one.plays().len(), 2);
    assert_eq!(p.after(&one), p.after(&Turn::parse("13/7 7/6").unwrap()));
    // A double's four steps written as two.
    let four = p.turn_as_written(roll(3, 3), &Turn::parse("13/7 13/7").unwrap()).unwrap();
    assert_eq!(four.plays().len(), 4);
    // Not a turn of this roll, and a turn that leaves a die unplayed.
    assert_eq!(p.turn_as_written(roll(3, 1), &Turn::parse("13/8").unwrap()), None);
    assert_eq!(p.turn_as_written(roll(6, 1), &Turn::parse("13/7").unwrap()), None);
}

#[test]
fn a_checker_written_through_a_blot_is_taken_to_pass_it_by() {
    // White on its 8, a Black blot on White's 7 (Black's 18) and on White's 2 (Black's 23): 6-1 from 8.
    let white = Layout { points: &[(8, 14), (13, 1)], bar: 0, off: 0 };
    let black = Layout { points: &[(18, 1), (23, 1), (1, 13)], bar: 0, off: 0 };
    let p = Position::from_parts(white, black, Side::White).unwrap();
    // 8/1 can go 8/7*/1 or 8/2*/1: both hit once, and either is the turn as written.
    let t = p.turn_as_written(roll(6, 1), &Turn::parse("8/1").unwrap()).unwrap();
    assert_eq!(t.plays().iter().filter(|p| p.hit).count(), 1);
    // 13/6 can go 13/7* /6 or 13/12/6: the one that hits nothing is taken.
    let t = p.turn_as_written(roll(6, 1), &Turn::parse("13/6").unwrap()).unwrap();
    assert!(t.plays().iter().all(|p| !p.hit), "{t}");
}

#[test]
fn a_cube_set_up_and_a_cube_out_of_play() {
    assert_eq!(Cube::new(1, None), Some(Cube::centred()));
    let c = Cube::new(4, Some(Side::Black)).unwrap();
    assert_eq!((c.value(), c.owner(), c.in_play()), (4, Some(Side::Black), true));
    assert!(c.may_double(Side::Black) && !c.may_double(Side::White));
    assert_eq!(Cube::new(3, None), None, "a cube is a power of two");
    assert_eq!(Cube::new(128, None), None);
    // A cube turned before play (automatic doubles) is centred at more than one.
    assert_eq!(Cube::new(2, None).map(|c| (c.value(), c.owner())), Some((2, None)));
    assert_eq!(Cube::new(1, Some(Side::White)), None, "an owned cube has been doubled");

    let mut off = Cube::out_of_play();
    assert_eq!((off.value(), off.owner(), off.in_play()), (1, None, false));
    assert!(!off.may_double(Side::White));
    assert_eq!(off.offer_by(Side::White), Err(CubeError::OutOfPlay));
}

#[test]
fn a_game_with_its_cube() {
    let mut g = Game::with_cube(Position::starting(), Cube::new(2, Some(Side::Black)).unwrap());
    g.play(roll(3, 1), &Turn::parse("8/5 6/5").unwrap()).unwrap();
    assert_eq!(g.cube().value(), 2);
    // White does not own the cube; Black does, and doubles to 4.
    g.play(roll(4, 2), &Turn::parse("8/4 6/4").unwrap()).unwrap();
    assert_eq!(g.offer_double(Side::White), Err(PlayError::Cube(CubeError::NotYours)));
    g.play(roll(2, 1), &Turn::parse("13/11 6/5").unwrap()).unwrap();
    g.offer_double(Side::Black).unwrap();
    g.take(Side::White).unwrap();
    assert_eq!((g.cube().value(), g.cube().owner()), (4, Some(Side::White)));

    // The Crawford game: nobody doubles.
    let mut crawford = Game::with_cube(Position::starting(), Cube::out_of_play());
    crawford.play(roll(3, 1), &Turn::parse("8/5 6/5").unwrap()).unwrap();
    assert_eq!(crawford.offer_double(Side::Black), Err(PlayError::Cube(CubeError::OutOfPlay)));
}
