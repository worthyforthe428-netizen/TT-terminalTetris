use std::io::{stdout, Stdout, Write};
use std::time::{Duration, Instant};

use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{self, ClearType},
};

const COLS: usize = 10;
const ROWS: usize = 20;



#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl Kind {
    fn all() -> [Kind; 7] {
        [Kind::I, Kind::O, Kind::T, Kind::S, Kind::Z, Kind::J, Kind::L]
    }

    fn color(self) -> Color {
        match self {
            Kind::I => Color::Cyan,
            Kind::O => Color::Yellow,
            Kind::T => Color::Magenta,
            Kind::S => Color::Green,
            Kind::Z => Color::Red,
            Kind::J => Color::Blue,
            Kind::L => Color::AnsiValue(208), // orange
        }
    }

    // Four rotation states, each a list of (row, col) offsets in a 4x4 box.
    fn cells(self, rot: usize) -> [(i32, i32); 4] {
        // Base shape in rotation 0, then rotated programmatically.
        let base: [(i32, i32); 4] = match self {
            Kind::I => [(1, 0), (1, 1), (1, 2), (1, 3)],
            Kind::O => [(0, 1), (0, 2), (1, 1), (1, 2)],
            Kind::T => [(0, 1), (1, 0), (1, 1), (1, 2)],
            Kind::S => [(0, 1), (0, 2), (1, 0), (1, 1)],
            Kind::Z => [(0, 0), (0, 1), (1, 1), (1, 2)],
            Kind::J => [(0, 0), (1, 0), (1, 1), (1, 2)],
            Kind::L => [(0, 2), (1, 0), (1, 1), (1, 2)],
        };
        // O never rotates.
        if self == Kind::O {
            return base;
        }
        // Rotate within a 4x4 box for I, 3x3 for the rest.
        let n = if self == Kind::I { 4 } else { 3 };
        let mut cells = base;
        for _ in 0..(rot % 4) {
            for c in cells.iter_mut() {
                let (r, col) = *c;
                // clockwise rotation in an n x n box: (r, c) -> (c, n-1-r)
                *c = (col, (n - 1) - r);
            }
        }
        cells
    }
}



#[derive(Clone, Copy)]
struct Piece {
    kind: Kind,
    rot: usize,
    row: i32, // top of the 4x4 box
    col: i32, // left of the 4x4 box
}

impl Piece {
    fn new(kind: Kind) -> Self {
        Piece {
            kind,
            rot: 0,
            row: -1, // spawn slightly above so pieces appear at the top
            col: 3,
        }
    }

    fn blocks(&self) -> [(i32, i32); 4] {
        let mut out = self.kind.cells(self.rot);
        for c in out.iter_mut() {
            c.0 += self.row;
            c.1 += self.col;
        }
        out
    }
}



struct Bag {
    items: Vec<Kind>,
    state: u64, // xorshift RNG state
}

impl Bag {
    fn new(seed: u64) -> Self {
        Bag {
            items: Vec::new(),
            state: seed | 1,
        }
    }

    fn next_u64(&mut self) -> u64 {
        // xorshift64
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    fn refill(&mut self) {
        let mut all = Kind::all().to_vec();
        // Fisher–Yates shuffle
        for i in (1..all.len()).rev() {
            let j = (self.next_u64() % (i as u64 + 1)) as usize;
            all.swap(i, j);
        }
        self.items = all;
    }

    fn pop(&mut self) -> Kind {
        if self.items.is_empty() {
            self.refill();
        }
        self.items.pop().unwrap()
    }
}



struct Game {
    // None = empty, Some(color) = settled block
    grid: [[Option<Color>; COLS]; ROWS],
    bag: Bag,
    current: Piece,
    next: Kind,
    hold: Option<Kind>,
    can_hold: bool,
    score: u64,
    lines: u64,
    level: u64,
    game_over: bool,
    paused: bool,
}

impl Game {
    fn new(seed: u64) -> Self {
        let mut bag = Bag::new(seed);
        let first = bag.pop();
        let next = bag.pop();
        Game {
            grid: [[None; COLS]; ROWS],
            bag,
            current: Piece::new(first),
            next,
            hold: None,
            can_hold: true,
            score: 0,
            lines: 0,
            level: 1,
            game_over: false,
            paused: false,
        }
    }

    fn collides(&self, p: &Piece) -> bool {
        for (r, c) in p.blocks() {
            if c < 0 || c >= COLS as i32 || r >= ROWS as i32 {
                return true;
            }
            if r >= 0 && self.grid[r as usize][c as usize].is_some() {
                return true;
            }
        }
        false
    }

    fn try_move(&mut self, dr: i32, dc: i32) -> bool {
        let mut p = self.current;
        p.row += dr;
        p.col += dc;
        if !self.collides(&p) {
            self.current = p;
            true
        } else {
            false
        }
    }

    fn try_rotate(&mut self, dir: i32) {
        let mut p = self.current;
        p.rot = ((p.rot as i32 + dir).rem_euclid(4)) as usize;
        // Simple wall-kick: try a few horizontal nudges.
        for &dc in &[0, -1, 1, -2, 2] {
            let mut q = p;
            q.col += dc;
            if !self.collides(&q) {
                self.current = q;
                return;
            }
        }
    }

    fn ghost(&self) -> Piece {
        let mut p = self.current;
        loop {
            let mut q = p;
            q.row += 1;
            if self.collides(&q) {
                break;
            }
            p = q;
        }
        p
    }

    fn lock(&mut self) {
        let color = self.current.kind.color();
        for (r, c) in self.current.blocks() {
            if r >= 0 && r < ROWS as i32 && c >= 0 && c < COLS as i32 {
                self.grid[r as usize][c as usize] = Some(color);
            }
        }
        self.clear_lines();
        self.spawn_next();
        self.can_hold = true;
    }

    fn clear_lines(&mut self) {
        let mut cleared = 0u64;
        let mut new_grid = [[None; COLS]; ROWS];
        let mut write_row = ROWS as i32 - 1;
        for r in (0..ROWS).rev() {
            let full = self.grid[r].iter().all(|c| c.is_some());
            if full {
                cleared += 1;
            } else {
                new_grid[write_row as usize] = self.grid[r];
                write_row -= 1;
            }
        }
        self.grid = new_grid;

        if cleared > 0 {
            self.lines += cleared;
            // Standard-ish scoring, scaled by level.
            let base = match cleared {
                1 => 100,
                2 => 300,
                3 => 500,
                _ => 800,
            };
            self.score += base * self.level;
            self.level = 1 + self.lines / 10;
        }
    }

    fn spawn_next(&mut self) {
        let kind = self.next;
        self.next = self.bag.pop();
        self.current = Piece::new(kind);
        if self.collides(&self.current) {
            self.game_over = true;
        }
    }

    fn hard_drop(&mut self) {
        let mut dropped = 0u64;
        while self.try_move(1, 0) {
            dropped += 1;
        }
        self.score += dropped * 2; // small bonus for hard drop
        self.lock();
    }

    fn soft_drop(&mut self) {
        if self.try_move(1, 0) {
            self.score += 1;
        } else {
            self.lock();
        }
    }

    // Called by gravity tick.
    fn step_down(&mut self) {
        if !self.try_move(1, 0) {
            self.lock();
        }
    }

    fn hold_piece(&mut self) {
        if !self.can_hold {
            return;
        }
        self.can_hold = false;
        match self.hold {
            Some(k) => {
                let cur = self.current.kind;
                self.current = Piece::new(k);
                self.hold = Some(cur);
                if self.collides(&self.current) {
                    self.game_over = true;
                }
            }
            None => {
                self.hold = Some(self.current.kind);
                self.spawn_next();
            }
        }
    }

    fn gravity_interval(&self) -> Duration {
        // Speeds up with level; floor at ~60ms.
        let ms = 800u64.saturating_sub((self.level - 1) * 70);
        Duration::from_millis(ms.max(60))
    }
}



const CELL: &str = "  "; // two spaces = one square (keeps aspect ratio)

fn draw(out: &mut Stdout, g: &Game) -> std::io::Result<()> {
    queue!(out, cursor::MoveTo(0, 0))?;

    // Build an overlay grid: settled blocks + ghost + current piece.
    let mut cells: [[Option<Color>; COLS]; ROWS] = g.grid;
    let mut ghost_cells = [[false; COLS]; ROWS];

    if !g.game_over {
        let ghost = g.ghost();
        for (r, c) in ghost.blocks() {
            if r >= 0 && r < ROWS as i32 && c >= 0 && c < COLS as i32 {
                ghost_cells[r as usize][c as usize] = true;
            }
        }
        for (r, c) in g.current.blocks() {
            if r >= 0 && r < ROWS as i32 && c >= 0 && c < COLS as i32 {
                cells[r as usize][c as usize] = Some(g.current.kind.color());
            }
        }
    }

    // Header
    queue!(out, Print("  RUST TETRIS\r\n"))?;
    queue!(out, Print("\r\n"))?;

    for r in 0..ROWS {
        // Left wall
        queue!(out, Print("  "))?;
        queue!(out, SetForegroundColor(Color::DarkGrey), Print("│"))?;
        for c in 0..COLS {
            match cells[r][c] {
                Some(color) => {
                    queue!(out, SetBackgroundColor(color), Print(CELL))?;
                }
                None => {
                    if ghost_cells[r][c] {
                        queue!(
                            out,
                            ResetColor,
                            SetForegroundColor(Color::DarkGrey),
                            Print("[]")
                        )?;
                    } else {
                        queue!(out, ResetColor, Print(" ."))?;
                    }
                }
            }
            queue!(out, ResetColor)?;
        }
        queue!(out, SetForegroundColor(Color::DarkGrey), Print("│"))?;
        queue!(out, ResetColor)?;

        // Side panel content on specific rows.
        let panel = side_panel_line(g, r);
        queue!(out, Print(panel))?;
        queue!(out, Print("\r\n"))?;
    }

    // Bottom wall
    queue!(out, Print("  "))?;
    queue!(out, SetForegroundColor(Color::DarkGrey))?;
    queue!(out, Print("└"))?;
    for _ in 0..COLS {
        queue!(out, Print("──"))?;
    }
    queue!(out, Print("┘"))?;
    queue!(out, ResetColor, Print("\r\n"))?;

    // Footer / status
    queue!(out, Print("\r\n"))?;
    if g.game_over {
        queue!(
            out,
            SetForegroundColor(Color::Red),
            Print("  GAME OVER — press r to restart, q to quit"),
            ResetColor,
            Print("\r\n")
        )?;
    } else if g.paused {
        queue!(
            out,
            SetForegroundColor(Color::Yellow),
            Print("  PAUSED — press p to resume"),
            ResetColor,
            Print("\r\n")
        )?;
    } else {
        queue!(
            out,
            SetForegroundColor(Color::DarkGrey),
            Print("  ←→ move  ↓ soft  ↑/x rot  z rot'  space drop  c hold  p pause  q quit"),
            ResetColor,
            Print("\r\n")
        )?;
    }

    out.flush()?;
    Ok(())
}

fn side_panel_line(g: &Game, r: usize) -> String {
    // Returns text drawn to the right of row r of the board.
    match r {
        1 => format!("   SCORE  {}", g.score),
        2 => format!("   LINES  {}", g.lines),
        3 => format!("   LEVEL  {}", g.level),
        5 => "   NEXT".to_string(),
        6 | 7 => mini_shape_line(g.next, r - 6),
        10 => "   HOLD".to_string(),
        11 | 12 => match g.hold {
            Some(k) => mini_shape_line(k, r - 11),
            None => "    —".to_string(),
        },
        _ => String::new(),
    }
}

// Two-line mini rendering of a tetromino for the NEXT/HOLD boxes.
fn mini_shape_line(kind: Kind, line: usize) -> String {
    let cells = kind.cells(0);
    // normalize into a small grid
    let mut grid = [[false; 4]; 2];
    for (r, c) in cells {
        let rr = r.clamp(0, 1) as usize;
        let cc = c.clamp(0, 3) as usize;
        grid[rr][cc] = true;
    }
    let mut s = String::from("    ");
    for c in 0..4 {
        s.push_str(if grid[line][c] { "■ " } else { "  " });
    }
    s
}



fn main() -> std::io::Result<()> {
    let mut out = stdout();
    terminal::enable_raw_mode()?;
    execute!(
        out,
        terminal::EnterAlternateScreen,
        cursor::Hide,
        terminal::Clear(ClearType::All)
    )?;

    let result = run(&mut out);

    execute!(out, cursor::Show, terminal::LeaveAlternateScreen)?;
    terminal::disable_raw_mode()?;
    result
}

fn seed_now() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x1234_5678_9abc_def0)
}

fn run(out: &mut Stdout) -> std::io::Result<()> {
    let mut game = Game::new(seed_now());
    let mut last_gravity = Instant::now();

    draw(out, &game)?;

    loop {
        // Input with a timeout so gravity can advance even without keypresses.
        let timeout = Duration::from_millis(16);
        if event::poll(timeout)? {
            if let Event::Key(KeyEvent {
                code,
                kind,
                modifiers,
                ..
            }) = event::read()?
            {
                // Only react to presses (ignore key-repeat "release" on some terms).
                if kind == KeyEventKind::Release {
                    continue;
                }
                // Ctrl+C quits.
                if modifiers.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
                    break;
                }

                if game.game_over {
                    match code {
                        KeyCode::Char('r') => {
                            game = Game::new(seed_now());
                            last_gravity = Instant::now();
                        }
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        _ => {}
                    }
                    draw(out, &game)?;
                    continue;
                }

                match code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('p') => game.paused = !game.paused,
                    _ if game.paused => {}
                    KeyCode::Left => {
                        game.try_move(0, -1);
                    }
                    KeyCode::Right => {
                        game.try_move(0, 1);
                    }
                    KeyCode::Down => game.soft_drop(),
                    KeyCode::Up | KeyCode::Char('x') => game.try_rotate(1),
                    KeyCode::Char('z') => game.try_rotate(-1),
                    KeyCode::Char(' ') => {
                        game.hard_drop();
                        last_gravity = Instant::now();
                    }
                    KeyCode::Char('c') => game.hold_piece(),
                    _ => {}
                }
                draw(out, &game)?;
            }
        }

        // Gravity.
        if !game.paused && !game.game_over && last_gravity.elapsed() >= game.gravity_interval() {
            game.step_down();
            last_gravity = Instant::now();
            draw(out, &game)?;
        }
    }

    Ok(())
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bag_yields_all_seven_each_cycle() {
        let mut bag = Bag::new(42);
        let mut counts = std::collections::HashMap::new();
        for _ in 0..7 {
            let k = bag.pop();
            *counts.entry(k as usize).or_insert(0) += 1;
        }
        assert_eq!(counts.len(), 7, "a 7-bag must contain each piece exactly once");
        assert!(counts.values().all(|&c| c == 1));
    }

    #[test]
    fn floor_collision_locks_piece() {
        let mut g = Game::new(1);
        while g.try_move(1, 0) {}
        g.step_down(); // should lock and spawn a new piece
        let filled = g.grid.iter().flatten().any(|c| c.is_some());
        assert!(filled, "piece should settle into the grid");
    }

    #[test]
    fn full_row_is_cleared() {
        let mut g = Game::new(1);
        let color = Some(Color::Cyan);
        for c in 0..COLS {
            g.grid[ROWS - 1][c] = color;
        }
        let lines_before = g.lines;
        g.clear_lines();
        assert_eq!(g.lines, lines_before + 1, "one line should be counted");
        assert!(
            g.grid[ROWS - 1].iter().all(|c| c.is_none()),
            "bottom row should be empty after a full clear"
        );
        assert!(g.score > 0, "clearing a line should award points");
    }

    #[test]
    fn walls_block_horizontal_moves() {
        let mut g = Game::new(1);
        for _ in 0..20 {
            g.try_move(0, -1);
        }
        let min_col = g.current.blocks().iter().map(|&(_, c)| c).min().unwrap();
        assert!(min_col >= 0, "piece must stay within the left wall");
    }

    #[test]
    fn rotation_keeps_four_blocks() {
        for &k in &Kind::all() {
            for rot in 0..4 {
                let p = Piece { kind: k, rot, row: 0, col: 3 };
                assert_eq!(p.blocks().len(), 4, "every piece has exactly 4 blocks");
            }
        }
    }
}
