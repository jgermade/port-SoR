//! Writes the viewers: HTML files that hold all that they show and work offline.
//!
//! They contain graphics from the user's ROM, so they must not be shared or committed.

use port_sor_core::{
    DataError,
    boxes::{BoxNumber, Owner},
    cast::{self, PLAYERS},
    palette::rgb,
    rom::Rom,
    round::{ROUNDS, Round},
    sprite::{CELL, Frame, MIRRORED, UPSIDE_DOWN},
};

const PLAYERS_PAGE: &str = include_str!("players.html");
const ROUNDS_PAGE: &str = include_str!("rounds.html");
const PLACEHOLDER: &str = "/*DATA*/null";

/// What the players do in each animation: the numbers are the same for the three. The names are ours, given by looking at them: the ROM has none.
const ACTIONS: [&str; 40] = [
    "Stand",
    "Land",
    "Walk",
    "Jump, start",
    "Jump",
    "Jumping kick",
    "Punch",
    "Low punch",
    "Kick",
    "Strike backwards",
    "Stand, one hand up",
    "Stand, two hands up",
    "Walk, one hand up",
    "Walk, two hands up",
    "Strike down, from above",
    "Strike down, from the side",
    "Strike across",
    "Crouch",
    "Get up",
    "Hit",
    "Knocked down",
    "Lie",
    "Throw forward",
    "Hold from the front",
    "Hold from behind",
    "Suplex",
    "Knee",
    "Strike while holding",
    "Bend over",
    "Arms up",
    "Kick, held in the air",
    "Vault over",
    "Kick, leaning",
    "Come round",
    "Lie still",
    "Thrown over",
    "Thrown back",
    "Spin in the air",
    "Flying strike",
    "Turn over",
];

/// The picture of a frame, with the position of the object in it.
pub struct Picture {
    /// From the object to the left side.
    pub left: i16,
    /// From the object to the top.
    pub top: i16,
    /// In pixels.
    pub width: usize,
    /// Row by row, from 0 to 15. 0 is transparent.
    pub pens: Vec<u8>,
}

impl Picture {
    /// Draws a frame from the ROM.
    pub fn draw(rom: &Rom, frame: &Frame) -> Result<Self, DataError> {
        let edges = |start: fn(&(i16, i16, i16, i16)) -> i16,
                     end: fn(&(i16, i16, i16, i16)) -> i16| {
            let sides = frame.pieces.iter().map(|piece| {
                let (across, down) = piece.cells();
                (piece.x, piece.y, piece.x + across * CELL, piece.y + down * CELL)
            });
            (
                sides.clone().map(|s| start(&s)).min().unwrap_or(0),
                sides.map(|s| end(&s)).max().unwrap_or(0),
            )
        };
        let (left, right) = edges(|s| s.0, |s| s.2);
        let (top, bottom) = edges(|s| s.1, |s| s.3);
        let (width, height) = ((right - left) as usize, (bottom - top) as usize);
        let mut pens = vec![0; width * height];
        for piece in &frame.pieces {
            let (across, down) = piece.cells();
            let mirrored = piece.attributes & MIRRORED != 0;
            let upside_down = piece.attributes & UPSIDE_DOWN != 0;
            for number in 0..across * down {
                let cell = cast::cell(rom, frame, (piece.attributes & 0x7FF) + number as u16)?
                    .ok_or(DataError { address: frame.address })?;
                let (column, row) = (number / down, number % down);
                let column = if mirrored { across - 1 - column } else { column };
                let row = if upside_down { down - 1 - row } else { row };
                for y in 0..8 {
                    for x in 0..8 {
                        let pen = cell.pixel(
                            if mirrored { 7 - x } else { x },
                            if upside_down { 7 - y } else { y },
                        );
                        let x = (piece.x - left + column * CELL) as usize + x;
                        let place =
                            &mut pens[((piece.y - top + row * CELL) as usize + y) * width + x];
                        if *place == 0 {
                            *place = pen;
                        }
                    }
                }
            }
        }
        Ok(Self { left, top, width, pens })
    }
}

fn frame_data(rom: &Rom, frame: &Frame, duration: u8) -> Result<String, DataError> {
    let picture = Picture::draw(rom, frame)?;
    let pixels: String = picture.pens.iter().map(|pen| format!("{pen:x}")).collect();
    let volume = |number: BoxNumber| {
        Ok(number.read(rom, Owner::Player)?.map_or("null".to_owned(), |v| {
            let [x, depth, height] =
                [v.x, v.depth, v.height].map(|range| format!("{},{}", range.start, range.length));
            format!("[{x},{depth},{height}]")
        }))
    };
    Ok(format!(
        "{{\"duration\":{duration},\"address\":\"{:06x}\",\"left\":{},\"top\":{},\"width\":{},\"attack\":{},\"body\":{},\"pixels\":\"{pixels}\"}}",
        frame.address,
        picture.left,
        picture.top,
        picture.width,
        volume(frame.attack)?,
        volume(frame.body)?,
    ))
}

/// Builds the viewer of the players.
pub fn players(rom: &Rom) -> Result<String, DataError> {
    let mut all = Vec::new();
    for player in &PLAYERS {
        let mut actions = Vec::new();
        for (action, name) in (0..player.actions).zip(ACTIONS) {
            let mut sides = Vec::new();
            for left in [false, true] {
                let Some(animation) = player.animation(rom, action, left)? else { continue };
                let durations = cast::durations(rom, &animation)?;
                let frames = animation.frames.iter().zip(durations);
                let frames =
                    frames.map(|(f, d)| frame_data(rom, f, d)).collect::<Result<Vec<_>, _>>()?;
                sides.push(format!("[{}]", frames.join(",\n")));
            }
            if !sides.is_empty() {
                actions.push(format!(
                    "{{\"name\":\"{name}\",\"number\":{action},\"sides\":[{}]}}",
                    sides.join(",")
                ));
            }
        }
        all.push(format!("{{\"name\":\"{}\",\"actions\":[{}]}}", player.name, actions.join(",")));
    }
    let data = format!(
        "{{\"colors\":{},\"players\":[{}]}}",
        colors(&cast::common_colors(rom)?[..16]),
        all.join(",")
    );
    Ok(PLAYERS_PAGE.replacen(PLACEHOLDER, &data, 1))
}

fn colors(colors: &[u16]) -> String {
    format!("{:?}", colors.iter().map(|color| rgb(*color)).collect::<Vec<_>>())
}

fn hex(bytes: impl IntoIterator<Item = u8>) -> String {
    bytes.into_iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Builds the viewer of the backgrounds.
pub fn rounds(rom: &Rom) -> Result<String, DataError> {
    let mut all = Vec::new();
    for number in 0..ROUNDS {
        let round = Round::read(rom, number)?;
        let mut palette = cast::common_colors(rom)?;
        round.colors(rom, &mut palette)?;
        let mut memory = Vec::new();
        for (place, cells) in &round.cells {
            memory.resize(memory.len().max(place + cells.len()), 0);
            memory[*place..place + cells.len()].copy_from_slice(cells);
        }
        let planes = round.planes.iter().map(|plane| {
            format!(
                "{{\"width\":{},\"height\":{},\"start\":{:?},\"map\":\"{}\",\"blocks\":\"{}\"}}",
                plane.width,
                plane.height,
                plane.start,
                hex(plane.map.iter().copied()),
                hex(plane.blocks.iter().flatten().flat_map(|cell| cell.to_be_bytes())),
            )
        });
        all.push(format!(
            "{{\"colors\":{},\"cells\":\"{}\",\"planes\":[{}]}}",
            colors(&palette),
            hex(memory),
            planes.collect::<Vec<_>>().join(",")
        ));
    }
    Ok(ROUNDS_PAGE.replacen(PLACEHOLDER, &format!("[{}]", all.join(",\n")), 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_have_one_place_for_the_data() {
        for page in [PLAYERS_PAGE, ROUNDS_PAGE] {
            assert_eq!(page.matches(PLACEHOLDER).count(), 1);
        }
    }
}
