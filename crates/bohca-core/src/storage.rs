//! A map of sizes: every game gets an area as large as its share of the disk.

/// A part of the map, in the unit of the whole.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tile {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Areas in proportion to `sizes`, as close to squares as they get when the largest come first.
/// This is the squarified treemap of Bruls, Huizing and van Wijk.
pub fn map(sizes: &[u64], width: f32, height: f32) -> Vec<Tile> {
    let total: f64 = sizes.iter().map(|size| *size as f64).sum();
    if total <= 0.0 || width <= 0.0 || height <= 0.0 {
        return vec![Tile::default(); sizes.len()];
    }
    let scale = f64::from(width) * f64::from(height) / total;
    let areas: Vec<f64> = sizes.iter().map(|size| *size as f64 * scale).collect();
    let mut tiles = Vec::with_capacity(sizes.len());
    let (mut x, mut y) = (0.0, 0.0);
    let (mut wide, mut high) = (f64::from(width), f64::from(height));
    let mut rest = &areas[..];
    while !rest.is_empty() {
        let side = f64::min(wide, high);
        let mut taken = 1;
        while taken < rest.len() && longest(&rest[..=taken], side) <= longest(&rest[..taken], side)
        {
            taken += 1;
        }
        let (row, others) = rest.split_at(taken);
        let sum: f64 = row.iter().sum();
        // A row stands along the shorter side and is as thick as its area needs.
        let thick = if side > 0.0 { sum / side } else { 0.0 };
        let mut along = 0.0;
        for area in row {
            let long = if thick > 0.0 { area / thick } else { 0.0 };
            tiles.push(if wide >= high {
                tile(x, y + along, thick, long)
            } else {
                tile(x + along, y, long, thick)
            });
            along += long;
        }
        if wide >= high {
            x += thick;
            wide = (wide - thick).max(0.0);
        } else {
            y += thick;
            high = (high - thick).max(0.0);
        }
        rest = others;
    }
    tiles
}

fn tile(x: f64, y: f64, width: f64, height: f64) -> Tile {
    Tile {
        x: x as f32,
        y: y as f32,
        width: width as f32,
        height: height as f32,
    }
}

/// How far the worst part of a row is from a square.
fn longest(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    if sum <= 0.0 || side <= 0.0 {
        return f64::MAX;
    }
    let thick = sum / side;
    row.iter()
        .map(|area| {
            let long = area / thick;
            f64::max(long / thick, thick / long)
        })
        .fold(0.0, f64::max)
}

/// How many of the sizes, largest first, get a place of their own on a map. The rest shares
/// one: areas of a few points can be neither read nor clicked.
pub fn worth_showing(sizes: &[u64], most: usize) -> usize {
    let total: u64 = sizes.iter().sum();
    let shown = (sizes.iter())
        .take(most)
        .take_while(|size| **size > 0 && size.saturating_mul(250) >= total)
        .count();
    let left = sizes[shown..].iter().filter(|size| **size > 0).count();
    // A shared place for one is no gain.
    if left == 1 { shown + 1 } else { shown }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1 << 30;

    #[test]
    fn every_game_gets_its_share_of_the_map() {
        let sizes = [120 * GB, 90 * GB, 60 * GB, 22 * GB, 9 * GB, GB, GB / 2];
        let total: u64 = sizes.iter().sum();
        for (width, height) in [(1100.0, 420.0), (300.0, 900.0), (500.0, 500.0)] {
            let tiles = map(&sizes, width, height);
            assert_eq!(tiles.len(), sizes.len());
            for (tile, size) in tiles.iter().zip(sizes) {
                let share = tile.width * tile.height / (width * height);
                assert!((share - size as f32 / total as f32).abs() < 0.001);
                assert!(tile.x > -0.01 && tile.x + tile.width < width + 0.01);
                assert!(tile.y > -0.01 && tile.y + tile.height < height + 0.01);
            }
            for (at, one) in tiles.iter().enumerate() {
                for other in &tiles[at + 1..] {
                    let across = f32::min(one.x + one.width, other.x + other.width)
                        - f32::max(one.x, other.x);
                    let down = f32::min(one.y + one.height, other.y + other.height)
                        - f32::max(one.y, other.y);
                    assert!(across < 0.01 || down < 0.01, "{one:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn equal_games_become_squares_and_nothing_breaks_without_sizes() {
        for tile in map(&[GB; 4], 400.0, 400.0) {
            assert!((tile.width - 200.0).abs() < 0.1 && (tile.height - 200.0).abs() < 0.1);
        }
        assert!(map(&[], 400.0, 400.0).is_empty());
        assert_eq!(map(&[0, 0], 400.0, 400.0), [Tile::default(); 2]);
        assert_eq!(map(&[GB], 0.0, 400.0), [Tile::default()]);
        let with_nothing = map(&[GB, 0], 400.0, 100.0);
        assert!((with_nothing[0].width - 400.0).abs() < 0.1);
        assert!(with_nothing[1].width * with_nothing[1].height < 0.1);
    }

    #[test]
    fn tiny_games_share_a_place() {
        assert_eq!(worth_showing(&[100 * GB, 50 * GB, GB, 1, 1, 1], 40), 3);
        assert_eq!(worth_showing(&[100 * GB, 50 * GB, 1], 40), 3);
        assert_eq!(worth_showing(&[GB; 50], 40), 40);
        assert_eq!(worth_showing(&[GB, 0, 0], 40), 1);
        assert_eq!(worth_showing(&[], 40), 0);
    }
}
