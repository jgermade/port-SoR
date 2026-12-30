//! Writes the viewer: one HTML file that holds every animation of a player and works offline.
//!
//! The file contains graphics from the user's ROM, so it must not be shared or committed.

use port_sor_core::{
    DataError,
    boxes::{BoxNumber, Owner},
    cast::{self, Player},
    palette::rgb,
    rom::Rom,
    sprite::{CELL, Frame, MIRRORED, UPSIDE_DOWN},
};

const TEMPLATE: &str = include_str!("viewer.html");
const PLACEHOLDER: &str = "/*DATA*/null";

/// What Axel does in each animation. The names are ours, given by looking at them: the ROM has none.
pub const AXEL_ACTIONS: [&str; 40] = [
    "Stand",
    "Land",
    "Walk",
    "Jump, start",
    "Jump",
    "Jumping kick",
    "Punch",
    "Low punch",
    "Kick",
    "Back fist",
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
    "Head butt",
    "Bend over",
    "Arms up",
    "Kick, held in the air",
    "Vault over",
    "",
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

/// Builds the viewer of a player.
pub fn page(rom: &Rom, player: &Player, names: &[&str]) -> Result<String, DataError> {
    let mut actions = Vec::new();
    for (action, name) in (0..player.actions).zip(names) {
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
    let colors: Vec<_> =
        cast::common_colors(rom)?[..16].iter().map(|color| format!("{:?}", rgb(*color))).collect();
    let data = format!("{{\"colors\":[{}],\"actions\":[{}]}}", colors.join(","), actions.join(","));
    Ok(TEMPLATE.replace("<!--NAME-->", player.name).replacen(PLACEHOLDER, &data, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_has_one_place_for_the_data() {
        assert_eq!(TEMPLATE.matches(PLACEHOLDER).count(), 1);
        assert_eq!(TEMPLATE.matches("<!--NAME-->").count(), 1);
    }
}
