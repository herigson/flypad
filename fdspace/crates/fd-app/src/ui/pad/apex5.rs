//! The Apex 5's drawing (DESIGN.md, section 7) and where each button is on it.

use super::Side::{Back, Front};
use super::{spot, Art};

pub static ART: Art = Art {
    front: include_str!("../../../assets/pad-front.svg"),
    back: include_str!("../../../assets/pad-back.svg"),
    // Home is left out: it can't be remapped. In the back view, the controller's right side is on the left.
    hotspots: &[
        spot(10, "lb", Front, 206., 52., 176., 50.), // LB
        spot(11, "rb", Front, 554., 52., 176., 50.), // RB
        spot(6, "view", Front, 302., 93., 38., 46.), // View
        spot(9, "menu", Front, 458., 93., 38., 46.), // Menu
        spot(14, "l3", Front, 184., 168., 108., 108.), // L3
        spot(15, "r3", Front, 486., 302., 108., 108.), // R3
        spot(0, "up", Front, 274., 272., 32., 36.), // up
        spot(2, "down", Front, 274., 332., 32., 36.), // down
        spot(3, "left", Front, 244., 302., 36., 30.), // left
        spot(1, "right", Front, 304., 302., 36., 30.), // right
        spot(4, "a", Front, 578., 210., 54., 54.), // A
        spot(5, "b", Front, 622., 166., 54., 54.), // B
        spot(7, "x", Front, 534., 166., 54., 54.), // X
        spot(8, "y", Front, 578., 122., 54., 54.), // Y
        spot(13, "rt", Back, 160., 78., 96., 70.), // RT
        spot(12, "lt", Back, 600., 78., 96., 70.), // LT
        spot(23, "top_right", Back, 258., 46., 92., 48.), // M6, top right
        spot(22, "top_left", Back, 502., 46., 92., 48.), // M5, top left
        spot(18, "rear_right", Back, 217., 297., 122., 74.), // M1, back right
        spot(19, "rear_left", Back, 543., 297., 122., 74.), // M2, back left
        spot(21, "paddle_right", Back, 238., 404., 122., 94.), // M4, right paddle
        spot(20, "paddle_left", Back, 522., 404., 122., 94.), // M3, left paddle
    ],
};
