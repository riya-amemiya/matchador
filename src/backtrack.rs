use super::hir::Look;
use super::nfa::{Nfa, State};
use super::pike::{Search, holds};
use super::sparse::SparseSet;

const EMPTY: u32 = u32::MAX;
const MATCH: u32 = u32::MAX;
const PLAIN: u32 = 0;
const LIST: u32 = u32::MAX;
const DEAD: u32 = LIST - 1;
const UNKNOWN: u32 = LIST - 2;
const MAX_TABLE: usize = 1 << 16;
const MAX_VISITED: usize = 1 << 15;
const MAX_GUARDED: usize = 1 << 8;

/// One path over a byte: the row after it, or `MATCH`, and the action on the
/// way. `PLAIN` is the action that does nothing. An entry of the table is a
/// step with `LIST` for its action when several paths take the byte, and
/// `next` is then the index of the list.
#[derive(Clone, Copy, Debug)]
struct Step {
    next: u32,
    action: u32,
}

#[derive(Clone, Debug, Default)]
struct Action {
    looks: Box<[Look]>,
    saves: Box<[u32]>,
}

#[derive(Clone, Copy, Debug)]
enum Frame {
    Take(Step, usize),
    Restore(u32, Option<usize>),
}

/// Why a walk ended before it knew the groups: the span is too long to mark
/// its positions, the marks have no bit for a new row, or the table is full.
enum Stop {
    Long,
    Wide,
    Full,
}

/// The steps of the searches so far. A row is an NFA state that a byte leads
/// to, and a column is a byte class or the end of the span. A list holds the
/// paths of an entry in priority order.
#[derive(Clone, Debug)]
struct Table {
    entries: Vec<Step>,
    states: Vec<u32>,
    rows: Vec<u32>,
    lists: Vec<Box<[Step]>>,
    actions: Vec<Action>,
    size: usize,
}

impl Table {
    fn clear(&mut self) {
        self.entries.clear();
        self.states.clear();
        self.rows.fill(EMPTY);
        self.lists.clear();
        self.actions.truncate(1);
        self.size = 0;
    }

    fn grow(&mut self, entries: usize) -> Result<(), Stop> {
        self.size += entries;
        if self.size > MAX_TABLE {
            return Err(Stop::Full);
        }
        Ok(())
    }

    fn row(&mut self, nfa: &Nfa, state: u32) -> Result<u32, Stop> {
        let row = self.rows[state as usize];
        if row != EMPTY {
            return Ok(row);
        }
        let row = self.entries.len();
        let stride = nfa.class_count + 1;
        self.grow(stride)?;
        let unknown = Step {
            next: MATCH,
            action: UNKNOWN,
        };
        self.entries.resize(row + stride, unknown);
        self.states.push(state);
        self.rows[state as usize] = row as u32;
        Ok(row as u32)
    }
}

#[derive(Clone, Debug)]
struct Closure {
    seen: SparseSet,
    guarded: Vec<(u32, Box<[Look]>)>,
    stack: Vec<(u32, usize, usize)>,
    looks: Vec<Look>,
    saves: Vec<u32>,
    steps: Vec<Step>,
}

impl Closure {
    /// Whether this path has to go on from `state`. An earlier path that
    /// reached it takes precedence only when this one passes every assertion
    /// of the earlier one too, because the earlier one can fail at the rest.
    fn enter(&mut self, state: u32) -> bool {
        if self.seen.insert(state) {
            if !self.looks.is_empty() {
                self.guarded.push((state, self.looks.as_slice().into()));
            }
            return true;
        }
        let mut earlier = self
            .guarded
            .iter()
            .filter(|(id, _)| *id == state)
            .peekable();
        if earlier.peek().is_none() || earlier.any(|(_, looks)| self.looks.starts_with(looks)) {
            return false;
        }
        self.guarded.push((state, self.looks.as_slice().into()));
        true
    }

    #[cold]
    #[inline(never)]
    fn fill(
        &mut self,
        nfa: &Nfa,
        table: &mut Table,
        row: usize,
        class: usize,
    ) -> Result<Step, Stop> {
        let byte = (0..=255u8).find(|&b| usize::from(nfa.classes[usize::from(b)]) == class);
        self.seen.clear();
        self.guarded.clear();
        self.steps.clear();
        self.stack.clear();
        self.stack
            .push((table.states[row / (nfa.class_count + 1)], 0, 0));
        while let Some((id, looks, saves)) = self.stack.pop() {
            self.looks.truncate(looks);
            self.saves.truncate(saves);
            if self.guarded.len() > MAX_GUARDED {
                return Err(Stop::Full);
            }
            if !self.enter(id) {
                continue;
            }
            let next = match &nfa.states[id as usize] {
                State::Split(alts) => {
                    let alts = alts.iter().rev();
                    self.stack.extend(alts.map(|&alt| (alt, looks, saves)));
                    continue;
                }
                State::Look { look, next } => {
                    self.looks.push(*look);
                    self.stack.push((*next, looks + 1, saves));
                    continue;
                }
                State::Save { slot, next } => {
                    self.saves.push(*slot);
                    self.stack.push((*next, looks, saves + 1));
                    continue;
                }
                State::Match(_) if byte.is_none() => MATCH,
                state => match byte.and_then(|byte| state.step(byte)) {
                    Some(next) => table.row(nfa, next)?,
                    None => continue,
                },
            };
            let action = if self.looks.is_empty() && self.saves.is_empty() && next != MATCH {
                PLAIN
            } else {
                table.grow(8)?;
                table.actions.push(Action {
                    looks: self.looks.as_slice().into(),
                    saves: self.saves.as_slice().into(),
                });
                (table.actions.len() - 1) as u32
            };
            self.steps.push(Step { next, action });
        }
        let step = match self.steps[..] {
            [] => Step {
                next: MATCH,
                action: DEAD,
            },
            [only] => only,
            _ => {
                table.grow(self.steps.len() + 2)?;
                table.lists.push(self.steps.as_slice().into());
                Step {
                    next: (table.lists.len() - 1) as u32,
                    action: LIST,
                }
            }
        };
        table.entries[row + class] = step;
        Ok(step)
    }
}

/// The rows that a walk reached at each position, `width` words for each,
/// and no marks while `width` is 0.
#[derive(Clone, Debug)]
struct Marks {
    words: Vec<u64>,
    width: usize,
}

impl Marks {
    fn open(&mut self, rows: usize, positions: usize) -> Result<(), Stop> {
        self.width = rows.div_ceil(64);
        let words = self.width * positions;
        if words > MAX_VISITED {
            return Err(Stop::Long);
        }
        self.words.clear();
        self.words.resize(words, 0);
        Ok(())
    }

    /// Marks `row` at `position`, and returns whether it had no mark.
    #[inline]
    fn add(&mut self, row: usize, position: usize) -> Result<bool, Stop> {
        if self.width == 0 {
            return Ok(true);
        }
        if row >= self.width * 64 {
            return Err(Stop::Wide);
        }
        let word = &mut self.words[position * self.width + row / 64];
        let before = *word;
        *word |= 1 << (row % 64);
        Ok(*word != before)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Cache {
    table: Table,
    closure: Closure,
    marks: Marks,
    stack: Vec<Frame>,
    off: bool,
}

impl Cache {
    pub(crate) fn new(nfa: &Nfa) -> Cache {
        Cache {
            table: Table {
                entries: Vec::new(),
                states: Vec::new(),
                rows: vec![EMPTY; nfa.states.len()],
                lists: Vec::new(),
                actions: vec![Action::default()],
                size: 0,
            },
            closure: Closure {
                seen: SparseSet::new(nfa.states.len()),
                guarded: Vec::new(),
                stack: Vec::new(),
                looks: Vec::new(),
                saves: Vec::new(),
                steps: Vec::new(),
            },
            marks: Marks {
                words: Vec::new(),
                width: 0,
            },
            stack: Vec::new(),
            off: false,
        }
    }

    fn walk(
        &mut self,
        nfa: &Nfa,
        input: &Search<'_>,
        slots: &mut [Option<usize>],
    ) -> Result<bool, Stop> {
        let Cache {
            table,
            closure,
            marks,
            stack,
            ..
        } = self;
        let hay = &input.hay[..input.end];
        let stride = nfa.class_count + 1;
        slots.fill(None);
        stack.clear();
        marks.width = 0;
        let mut row = table.row(nfa, nfa.start)? as usize;
        let mut at = input.at;
        loop {
            let class = hay.get(at).map_or(nfa.class_count, |&byte| {
                usize::from(nfa.classes[usize::from(byte)])
            });
            let mut step = table.entries[row + class];
            if step.action == PLAIN && marks.width == 0 {
                row = step.next as usize;
                at += 1;
                continue;
            }
            if step.action == UNKNOWN {
                step = closure.fill(nfa, table, row, class)?;
            }
            if step.action == LIST {
                if marks.width == 0 {
                    marks.open(table.states.len(), hay.len() - input.at + 1)?;
                }
                let steps = &table.lists[step.next as usize];
                step = steps[0];
                let rest = steps[1..].iter().rev();
                stack.extend(rest.map(|&step| Frame::Take(step, at)));
            }
            loop {
                if step.action != DEAD {
                    let Action { looks, saves } = &table.actions[step.action as usize];
                    if looks
                        .iter()
                        .all(|&look| holds(look, input.hay, at, nfa.term))
                    {
                        for &slot in &**saves {
                            let before = slots[slot as usize].replace(at);
                            if marks.width > 0 {
                                stack.push(Frame::Restore(slot, before));
                            }
                        }
                        if step.next == MATCH {
                            return Ok(true);
                        }
                        row = step.next as usize;
                        at += 1;
                        if marks.add(row / stride, at - input.at)? {
                            break;
                        }
                    }
                }
                step = loop {
                    match stack.pop() {
                        Some(Frame::Restore(slot, before)) => slots[slot as usize] = before,
                        Some(Frame::Take(step, from)) => {
                            at = from;
                            break step;
                        }
                        None => return Ok(false),
                    }
                };
            }
        }
    }

    /// Finds the groups of a match whose span is known, by following the
    /// paths of the NFA in priority order, and returns `false` when it did
    /// not find them.
    ///
    /// While the next byte leaves a single path, the search takes one step
    /// in the table for each byte and keeps nothing to come back to. From
    /// the first byte that leaves several, it marks each row at each
    /// position that it reaches and never goes on from one twice, so its
    /// time stays linear in the span.
    pub(crate) fn search(
        &mut self,
        nfa: &Nfa,
        input: &Search<'_>,
        slots: &mut [Option<usize>],
    ) -> bool {
        while !self.off {
            let empty = self.table.states.is_empty();
            match self.walk(nfa, input, slots) {
                Ok(found) => return found,
                Err(Stop::Long) => break,
                Err(Stop::Wide) => {}
                Err(Stop::Full) => {
                    self.off = empty;
                    self.table.clear();
                }
            }
        }
        false
    }
}
