//! The text of a file, changed piece by piece without touching the rest of it: order, comments and
//! empty lines stay as whoever wrote it left them.
//!
//! A comment belongs to what it touches. What stands above a table with an empty line between, such as an
//! explanation of all the tables that follow, belongs to the place instead: it stays there when the
//! table goes elsewhere.

use toml_edit::{
    Array, ArrayOfTables, Decor, DocumentMut, InlineTable, Item, RawString, Table, TomlError, Value,
};

use crate::fields::table::Step;

#[derive(Clone, Debug, Default)]
pub struct Document(DocumentMut);

impl Document {
    pub fn new(text: &str) -> Result<Self, TomlError> {
        text.parse().map(Self)
    }

    pub fn text(&self) -> String {
        self.0.to_string()
    }

    /// Writes a value where `path` says, making the tables on the way if there are none. Of a list only
    /// the numbers that differ are written. Says whether there is such a place.
    pub fn set(&mut self, path: &[Step], value: &toml::Value) -> bool {
        let bare = |table: &Table| !table.iter().any(|(_, item)| item.is_value());
        let was_bare = bare(&self.0);
        let done = set(self.0.as_item_mut(), path, value);
        if was_bare && !bare(&self.0) {
            self.head(path);
        }
        done
    }

    /// The first key outside any table has just been written, above the tables: what opens the file goes
    /// above it.
    fn head(&mut self, path: &[Step]) {
        let Some(table) = first(&mut self.0) else {
            return;
        };
        let (place, own) = split(&prefix(table.decor()));
        table.decor_mut().set_prefix(format!("\n{own}"));
        if let Some(Step::Key(key)) = path.first()
            && let Some(mut key) = self.0.key_mut(key)
        {
            key.leaf_decor_mut().set_prefix(place);
        }
    }

    /// Takes a key away, and with it a table that is left with nothing in it.
    pub fn take_out(&mut self, path: &[Step]) {
        let Some((Step::Key(key), outer)) = path.split_last() else {
            return;
        };
        let Some(table) = find(self.0.as_item_mut(), outer).and_then(Item::as_table_mut) else {
            return;
        };
        let keys: Vec<String> = table.iter().map(|(key, _)| key.to_owned()).collect();
        let Some(at) = keys.iter().position(|k| k == key) else {
            return;
        };
        let said = table.key(key).map(|key| split(&prefix(key.leaf_decor())).0);
        let gone = table.remove(key);
        // What stands above several tables stays with those that are left.
        if let Some(Item::Table(gone)) = gone {
            let said = split(&prefix(gone.decor())).0;
            let next = keys.get(at + 1).and_then(|key| table.get_mut(key));
            if let Some(next) = next.and_then(Item::as_table_mut)
                && said.contains('#')
            {
                let own = prefix(next.decor());
                next.decor_mut().set_prefix(said + own.trim_start());
            }
        }
        if let Some(said) = said.filter(|said| said.contains('#')) {
            let next = keys
                .get(at + 1)
                .filter(|key| table[key.as_str()].is_value());
            if let Some(mut next) = next.and_then(|key| table.key_mut(key)) {
                let own = prefix(next.leaf_decor());
                next.leaf_decor_mut().set_prefix(said + own.trim_start());
            } else if outer.is_empty()
                && let Some(first) = first(table)
            {
                let own = prefix(first.decor());
                first.decor_mut().set_prefix(said + own.trim_start());
            }
        }
        if table.is_empty() && !outer.is_empty() {
            self.take_out(outer);
        }
    }

    /// Adds the table that `text` says at the end of a list, which is made if there is none.
    pub fn add(&mut self, list: &str, text: &str) {
        let mut table = text
            .parse::<DocumentMut>()
            .expect("valid")
            .as_table()
            .clone();
        table.set_position(None);
        table.decor_mut().set_prefix("\n");
        let none = || Item::ArrayOfTables(ArrayOfTables::new());
        let list = self.0.entry(list).or_insert_with(none);
        if let Some(list) = list.as_array_of_tables_mut() {
            list.push(table);
        }
    }

    /// Puts a value into a list that is written as one, not at its beginning, laid out like those beside it.
    pub fn insert(&mut self, path: &[Step], at: usize, value: &toml::Value) {
        let list = find(self.0.as_item_mut(), path).and_then(Item::as_array_mut);
        let Some(list) = list.filter(|list| (1..=list.len()).contains(&at)) else {
            return;
        };
        let above = |at: usize| list.get(at).map(|value| prefix(value.decor()));
        let like = above(at).or_else(|| above(at - 1)).unwrap_or_default();
        let mut new = plain(value);
        match like.rfind('\n') {
            None => new.decor_mut().set_prefix(" "),
            // On a line of its own. The comment on the line before stays there.
            Some(line) => {
                let next = above(at).unwrap_or_else(|| trailing(list));
                let (comment, rest) = cut(&next);
                new.decor_mut()
                    .set_prefix(format!("{comment}{}", &like[line..]));
                match list.get_mut(at) {
                    Some(next) => next.decor_mut().set_prefix(rest),
                    None => list.set_trailing(rest),
                }
            }
        }
        list.insert_formatted(at, new);
    }

    /// Takes a value out of such a list, with the comments on it.
    pub fn pull(&mut self, path: &[Step], at: usize) {
        let list = find(self.0.as_item_mut(), path).and_then(Item::as_array_mut);
        let Some(list) = list.filter(|list| at < list.len()) else {
            return;
        };
        let gone = prefix(list.remove(at).decor());
        // What stands before its line is about the one before it.
        let (comment, _) = cut(&gone);
        if let Some(next) = list.get_mut(at) {
            let above = prefix(next.decor());
            next.decor_mut()
                .set_prefix(format!("{comment}{}", cut(&above).1));
        } else {
            let above = trailing(list);
            let comment = if comment.contains('#') { comment } else { "" };
            list.set_trailing(format!("{comment}{}", cut(&above).1));
        }
    }

    /// Copies a table, or a list of them, out of another file, with what is said of it, after all the others
    /// that are in the same place.
    pub fn graft(&mut self, path: &[&str], other: &Self) {
        let Some((key, outer)) = path.split_last() else {
            return;
        };
        let steps = |keys: &[&str]| -> Vec<Step> {
            keys.iter().map(|key| Step::Key((*key).into())).collect()
        };
        let mut other = other.clone();
        let Some(mut item) = find(other.0.as_item_mut(), &steps(path)).cloned() else {
            return;
        };
        let alone = |table: &mut Table| {
            unplace(table);
            let own = split(&prefix(table.decor())).1;
            table.decor_mut().set_prefix(format!("\n{own}"));
        };
        match &mut item {
            Item::Table(table) => alone(table),
            Item::ArrayOfTables(list) => list.iter_mut().for_each(alone),
            _ => {}
        }
        let to = find(self.0.as_item_mut(), &steps(outer)).and_then(Item::as_table_mut);
        if let Some(to) = to {
            to.insert(key, item);
        }
    }

    /// Removes one of the tables of a list. What is said of the place goes to the next, if there is one.
    pub fn remove(&mut self, list: &str, at: usize) {
        self.arrange(list, |tables, places| {
            if at >= tables.len() {
                return;
            }
            tables.remove(at);
            let said = places.remove(at);
            if let Some(next) = places.get_mut(at).filter(|_| said.contains('#')) {
                *next = said + next.trim_start_matches('\n');
            }
        });
        let empty = |item: &Item| {
            item.as_array_of_tables()
                .is_some_and(ArrayOfTables::is_empty)
        };
        if self.0.get(list).is_some_and(empty) {
            self.0.remove(list);
        }
    }

    /// Repeats one of the tables of a list right after itself, without what is said of it.
    pub fn copy(&mut self, list: &str, at: usize) {
        self.arrange(list, |tables, places| {
            if let Some(mut copy) = tables.get(at).cloned() {
                copy.decor_mut().set_prefix("");
                tables.insert(at + 1, copy);
                places.insert(at + 1, "\n".into());
            }
        });
    }

    /// Moves one of the tables of a list to another place in it.
    pub fn shift(&mut self, list: &str, from: usize, to: usize) {
        self.arrange(list, |tables, _| {
            if from < tables.len() && to < tables.len() {
                let table = tables.remove(from);
                tables.insert(to, table);
            }
        });
    }

    /// Changes which tables a list has and in what order. While that is done each has only the comment
    /// of its own, and those of the places are apart.
    fn arrange(&mut self, list: &str, change: impl FnOnce(&mut Vec<Table>, &mut Vec<String>)) {
        let Some(list) = self.0.get_mut(list).and_then(Item::as_array_of_tables_mut) else {
            return;
        };
        let mut tables: Vec<Table> = list.iter().cloned().collect();
        let begin = tables.first().and_then(Table::position);
        let mut places = Vec::new();
        for table in &mut tables {
            let (place, own) = split(&prefix(table.decor()));
            table.decor_mut().set_prefix(own);
            places.push(place);
        }
        change(&mut tables, &mut places);
        for (table, place) in tables.iter_mut().zip(&places) {
            // All of a table follows its head, and each table the one before it.
            unplace(table);
            let own = prefix(table.decor());
            table.decor_mut().set_prefix(format!("{place}{own}"));
        }
        if let Some(table) = tables.first_mut() {
            table.set_position(begin);
        }
        *list = tables.into_iter().collect();
    }
}

fn prefix(decor: &Decor) -> String {
    let text = decor.prefix().and_then(RawString::as_str);
    text.unwrap_or_default().to_owned()
}

/// What stands after the last value of a list.
fn trailing(list: &Array) -> String {
    list.trailing().as_str().unwrap_or_default().to_owned()
}

/// What stands before a value of a list: what is on the line of the one before it, and the rest.
fn cut(above: &str) -> (&str, &str) {
    above.split_at(above.find('\n').unwrap_or(above.len()))
}

/// What stands above something: what belongs to the place, and what belongs to the thing.
fn split(above: &str) -> (String, String) {
    let at = match above.rfind("\n\n") {
        Some(at) => at + 2,
        None => above.len() - above.trim_start_matches('\n').len(),
    };
    (above[..at].to_owned(), above[at..].to_owned())
}

/// The table that is written first of those inside another.
fn first(table: &mut Table) -> Option<&mut Table> {
    let inner = table.iter_mut().filter_map(|(_, item)| match item {
        Item::Table(table) => match table.is_implicit() {
            true => first(table),
            false => Some(table),
        },
        Item::ArrayOfTables(list) => list.get_mut(0),
        _ => None,
    });
    // One without a position has just been added, at the end.
    inner.min_by_key(|table| table.position().unwrap_or(isize::MAX))
}

/// Lets a table, and all in it, be written after what comes before it.
fn unplace(table: &mut Table) {
    table.set_position(None);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(table) => unplace(table),
            Item::ArrayOfTables(list) => list.iter_mut().for_each(unplace),
            _ => {}
        }
    }
}

fn find<'a>(item: &'a mut Item, path: &[Step]) -> Option<&'a mut Item> {
    let Some((step, rest)) = path.split_first() else {
        return Some(item);
    };
    let inner = match step {
        Step::Key(key) => item.get_mut(key.as_str()),
        Step::At(at) => item.get_mut(*at),
    };
    find(inner?, rest)
}

fn set(item: &mut Item, path: &[Step], new: &toml::Value) -> bool {
    let Some((step, rest)) = path.split_first() else {
        match item {
            Item::Value(value) => renew(value, new),
            _ => *item = Item::Value(plain(new)),
        }
        return true;
    };
    if let Item::Value(value) = item {
        let before = length(value);
        let done = set_within(value, path, new);
        keep_column(value, before);
        return done;
    }
    match (step, item) {
        (Step::At(at), Item::ArrayOfTables(list)) => {
            match (list.get_mut(*at), rest.split_first()) {
                (Some(table), Some((Step::Key(key), rest))) => set_key(table, key, rest, new),
                _ => false,
            }
        }
        (Step::Key(key), Item::Table(table)) => set_key(table, key, rest, new),
        _ => false,
    }
}

fn set_key(table: &mut Table, key: &str, rest: &[Step], new: &toml::Value) -> bool {
    if let Some(item) = table.get_mut(key) {
        return set(item, rest, new);
    }
    if rest.iter().any(|step| matches!(step, Step::At(_))) {
        // There is no list to find it in.
        return false;
    }
    let mut item = match rest.len() {
        0 => Item::None,
        _ => {
            let mut table = Table::new();
            // Written only if it has keys of its own.
            table.set_implicit(true);
            Item::Table(table)
        }
    };
    let done = set(&mut item, rest, new);
    table.insert(key, item);
    done
}

fn set_within(value: &mut Value, path: &[Step], new: &toml::Value) -> bool {
    let Some((step, rest)) = path.split_first() else {
        renew(value, new);
        return true;
    };
    let inner = match (step, value) {
        (Step::At(at), Value::Array(list)) => list.get_mut(*at),
        (Step::Key(key), Value::InlineTable(table)) => table.get_mut(key),
        _ => None,
    };
    inner.is_some_and(|inner| set_within(inner, rest, new))
}

/// Gives a value another content, with the same comments and spaces around it.
fn renew(old: &mut Value, new: &toml::Value) {
    let before = length(old);
    match (&mut *old, new) {
        // Number by number, as the list may be laid out over several lines.
        (Value::Array(old), toml::Value::Array(new)) if old.len() == new.len() => {
            for (old, new) in old.iter_mut().zip(new) {
                renew(old, new);
            }
        }
        (old, new) => {
            // 0.30 stays as it is if it is to be 0.3.
            if !same(old, new) {
                let decor = old.decor().clone();
                *old = plain(new);
                *old.decor_mut() = decor;
            }
        }
    }
    keep_column(old, before);
}

fn same(written: &Value, new: &toml::Value) -> bool {
    match (written, new) {
        (Value::String(a), toml::Value::String(b)) => a.value() == b,
        (Value::Integer(a), toml::Value::Integer(b)) => a.value() == b,
        (Value::Float(a), toml::Value::Float(b)) => a.value() == b,
        (Value::Boolean(a), toml::Value::Boolean(b)) => a.value() == b,
        _ => false,
    }
}

/// A value as it is written, without what is around it.
fn bare(value: &Value) -> String {
    value.clone().decorated("", "").to_string()
}

/// How far a value reaches to the right, in letters: of one over several lines the last counts.
fn length(value: &Value) -> usize {
    let text = bare(value);
    text.rsplit('\n').next().unwrap_or(&text).chars().count()
}

/// Puts the comment after a value back in its column, if there is room, now that the value is no longer
/// `before` letters long.
fn keep_column(value: &mut Value, before: usize) {
    let now = length(value);
    let after = value.decor().suffix().and_then(RawString::as_str);
    if let Some((gap, comment)) = after.and_then(|after| after.split_once('#'))
        && now != before
        && gap.chars().all(|letter| letter == ' ')
    {
        let gap = (gap.len() + before).saturating_sub(now).max(1);
        let after = format!("{:gap$}#{comment}", "");
        value.decor_mut().set_suffix(after);
    }
}

fn plain(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(text) => text.as_str().into(),
        toml::Value::Integer(number) => (*number).into(),
        toml::Value::Float(number) => (*number).into(),
        toml::Value::Boolean(on) => (*on).into(),
        toml::Value::Array(list) => list.iter().map(plain).collect::<Array>().into(),
        toml::Value::Table(table) => {
            let table = table
                .iter()
                .map(|(key, value)| (key.as_str(), plain(value)));
            table.collect::<InlineTable>().into()
        }
        // No file of ours has one.
        toml::Value::Datetime(time) => time.to_string().into(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::fields::table::{groups, value};

    const PROVING: &str = include_str!("../../../../assets/worlds/proving.toml");
    const LOOK: &str = include_str!("../../../../assets/worlds/proving.look.toml");
    const CAR: &str = include_str!("../../../../assets/vehicles/car.toml");
    const ALPS: &str = include_str!("../../../../assets/worlds/alps.toml");

    fn path(text: &str) -> Vec<Step> {
        let step = |s: &str| match s.parse() {
            Ok(at) => Step::At(at),
            Err(_) => Step::Key(s.into()),
        };
        text.split('.').map(step).collect()
    }

    fn shipped() -> Vec<(String, String)> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut files = Vec::new();
        for folder in ["vehicles", "worlds"] {
            for file in fs::read_dir(assets.join(folder)).unwrap().flatten() {
                let name = file.file_name().into_string().unwrap();
                files.push((name, fs::read_to_string(file.path()).unwrap()));
            }
        }
        assert!(files.len() >= 36);
        files
    }

    /// The lines that differ, side by side.
    fn differing<'a>(a: &'a str, b: &'a str) -> Vec<(&'a str, &'a str)> {
        assert_eq!(a.lines().count(), b.lines().count(), "{b}");
        a.lines().zip(b.lines()).filter(|(a, b)| a != b).collect()
    }

    /// Another value of the same type.
    fn other(value: &toml::Value) -> toml::Value {
        match value {
            toml::Value::Float(v) => (v * 3.0 + 1.25).into(),
            toml::Value::Integer(v) => (v + 1).into(),
            toml::Value::Boolean(v) => (!v).into(),
            toml::Value::String(v) => format!("{v}x").into(),
            toml::Value::Array(list) => list.iter().map(other).collect::<Vec<_>>().into(),
            _ => panic!("{value} is not a plain value"),
        }
    }

    #[test]
    fn every_shipped_file_comes_out_as_it_went_in() {
        for (name, text) in shipped() {
            assert_eq!(Document::new(&text).unwrap().text(), text, "{name}");
        }
    }

    /// As the fields write it: row by row, whether or not the numbers are the same.
    #[test]
    fn a_changed_row_changes_its_line_alone_and_no_comment_moves() {
        let mut rows = 0;
        for (name, text) in shipped() {
            let file: toml::Table = toml::from_str(&text).unwrap();
            for row in groups(&file).into_iter().flat_map(|g| g.rows) {
                let was = value(&file, &row.path).unwrap();
                let mut document = Document::new(&text).unwrap();
                assert!(document.set(&row.path, was));
                assert_eq!(document.text(), text, "{name}: {}", row.name);

                let new = other(was);
                assert!(document.set(&row.path, &new));
                let now = document.text();
                let read: toml::Table = toml::from_str(&now).unwrap();
                assert_eq!(value(&read, &row.path), Some(&new), "{name}: {}", row.name);
                for (old, new) in differing(&text, &now) {
                    let (Some(at), Some(to)) = (old.find('#'), new.find('#')) else {
                        assert!(!old.contains('#'), "{name}: {old}");
                        continue;
                    };
                    assert_eq!(old[at..], new[to..], "{name}");
                    // It moves only if the value needs the room.
                    assert!(at == to || new[..to].ends_with(|c| c != ' ') || at < to);
                    assert!(at == to || !new[..to].ends_with("  "), "{name}: {new}");
                }
                assert!(document.set(&row.path, was));
                rows += 1;
            }
        }
        assert!(rows > 2000, "{rows}");
    }

    #[test]
    fn a_comment_stays_in_its_column() {
        let mut document = Document::new(PROVING).unwrap();
        assert!(document.set(&path("obstacles.0.length"), &100.25.into()));
        assert!(document.set(&path("obstacles.0.heading"), &(-7).into()));
        let text = document.text();
        assert!(text.contains("length = 100.25               # along the slope"));
        assert_eq!(differing(PROVING, &text).len(), 2);
    }

    #[test]
    fn a_new_key_goes_where_a_person_would_write_it() {
        let mut document = Document::new(ALPS).unwrap();
        assert!(document.set(&path("land.warp"), &500.0.into()));
        assert!(document.set(&path("bumps.height"), &0.2.into()));
        let text = document.text();
        assert!(
            text.contains("plains = 160.0\nwarp = 500.0\n\n[mountains]"),
            "{text}"
        );
        assert!(
            text.ends_with("waves = 0.1\n\n[bumps]\nheight = 0.2\n"),
            "{text}"
        );
        document.take_out(&path("land.warp"));
        document.take_out(&path("bumps.height"));
        assert_eq!(document.text(), ALPS, "as if nothing had been");

        // The first key outside any table, below what opens the file and above the tables.
        let mut document = Document::new(LOOK).unwrap();
        assert!(document.set(&path("hour"), &18.5.into()));
        let text = document.text();
        let opening = LOOK.lines().next().unwrap();
        assert!(
            text.starts_with(&format!("{opening}\n\nhour = 18.5\n\n[ground]")),
            "{text}"
        );
        document.take_out(&path("hour"));
        assert_eq!(document.text(), LOOK);

        assert!(
            !document.set(&path("nothing.3"), &1.0.into()),
            "no such list"
        );
        assert!(!document.set(&path("ground.grass.7"), &1.0.into()));
        assert_eq!(document.text(), LOOK);
    }

    #[test]
    fn a_comment_goes_with_its_table_and_one_on_all_of_them_stays() {
        const ALL: [&str; 2] = [
            "The first patch that holds a point wins",
            "The name gives the colour",
        ];
        let names = |document: &Document| -> Vec<String> {
            let file: toml::Table = toml::from_str(&document.text()).unwrap();
            let list = file["obstacles"].as_array().unwrap();
            list.iter()
                .map(|o| o["name"].as_str().unwrap().into())
                .collect()
        };
        let mut document = Document::new(PROVING).unwrap();
        let were = names(&document);
        document.remove("patches", 0);
        document.remove("obstacles", 0);
        let text = document.text();
        assert!(
            ALL.iter().all(|said| text.matches(said).count() == 1),
            "{text}"
        );
        assert!(
            !text.contains("Straight ahead of the start"),
            "that was the ramp"
        );
        assert!(
            text.contains("of the world.\n\n# A slalom on the left.\n[[obstacles]]"),
            "{text}"
        );
        assert_eq!(names(&document), were[1..]);

        document.copy("obstacles", 0);
        let text = document.text();
        assert_eq!(text.matches("A slalom on the left").count(), 1);
        assert!(
            text.contains("-12.0]\n\n[[obstacles]]\nname = \"pylon\""),
            "{text}"
        );
        assert_eq!(names(&document)[..3], ["pylon", "pylon", "bump"]);

        // The wall comes first, below what is said of all.
        document.shift("obstacles", 6, 0);
        assert_eq!(names(&document)[..2], ["wall", "pylon"]);
        let text = document.text();
        assert!(
            text.contains("of the world.\n\n# At the end of the asphalt.\n[[obstacles]]"),
            "{text}"
        );
        document.shift("obstacles", 0, 6);
        document.remove("obstacles", 1);
        assert_eq!(names(&document), were[1..]);

        for _ in 0..9 {
            document.remove("patches", 0);
        }
        assert!(!document.text().contains("[[patches]]"));
    }

    #[test]
    fn a_table_is_moved_with_the_tables_in_it() {
        let read =
            |document: &Document| -> toml::Table { toml::from_str(&document.text()).unwrap() };
        let mut document = Document::new(CAR).unwrap();
        let was = read(&document);
        document.shift("axles", 0, 1);
        let now = read(&document);
        assert_eq!(now["axles"][0], was["axles"][1]);
        assert_eq!(now["axles"][1], was["axles"][0]);
        document.shift("axles", 0, 1);
        assert_eq!(document.text(), CAR);
        document.copy("axles", 0);
        assert_eq!(read(&document)["axles"][1], was["axles"][0]);
        assert_eq!(read(&document)["axles"][2], was["axles"][1]);
    }

    #[test]
    fn a_table_is_taken_from_another_file_with_what_is_said_of_it() {
        let other = Document::new(
            "# All of them.\n\n# Red.\n[paints.red]\ncolour = 1 # bright\n\n# Legs.\n[[legs]]\nlong = 2\n[legs.spring]\n\
             soft = 3\n\n[[legs]]\nlong = 4\n",
        )
        .unwrap();
        let mut own = Document::new("[paints.blue]\ncolour = 5\n\n[body]\nmass = 6\n").unwrap();
        own.graft(&["paints", "red"], &other);
        own.graft(&["legs"], &other);
        own.graft(&["wings"], &other);
        assert_eq!(
            own.text(),
            "[paints.blue]\ncolour = 5\n\n# Red.\n[paints.red]\ncolour = 1 # bright\n\n[body]\nmass = 6\n\n# \
             Legs.\n[[legs]]\nlong = 2\n[legs.spring]\nsoft = 3\n\n[[legs]]\nlong = 4\n"
        );
    }

    #[test]
    fn what_is_said_of_several_tables_stays_when_the_first_goes() {
        let mut document = Document::new(
            "mass = 1\n\n# The paints.\n\n# Red.\n[paints.red]\na = 1\n\n# Blue.\n[paints.blue]\na = 2\n",
        )
        .unwrap();
        document.take_out(&["paints", "red"].map(|key| Step::Key(key.into())));
        assert_eq!(
            document.text(),
            "mass = 1\n\n# The paints.\n\n# Blue.\n[paints.blue]\na = 2\n"
        );
    }

    #[test]
    fn a_list_grows_and_shrinks_as_it_is_laid_out() {
        let point = |n: f64| toml::Value::from(vec![n, n]);
        let points = path("roads.0.points");
        let head = "[[roads]]\npoints = ";
        let read = |list: &str| Document::new(&format!("{head}{list}\n")).unwrap();
        let several =
            "[\n    [1.0, 1.0], # one\n    # Two.\n    [2.0, 2.0],\n    [3.0, 3.0], # three\n]";
        for (list, at, longer) in [
            (
                "[[1.0, 1.0], [2.0, 2.0]]",
                1,
                "[[1.0, 1.0], [9.0, 9.0], [2.0, 2.0]]",
            ),
            (
                "[[1.0, 1.0], [2.0, 2.0]]",
                2,
                "[[1.0, 1.0], [2.0, 2.0], [9.0, 9.0]]",
            ),
            (
                several,
                1,
                "[\n    [1.0, 1.0], # one\n    [9.0, 9.0],\n    # Two.\n    [2.0, 2.0],\n    [3.0, 3.0], # three\n]",
            ),
            (
                several,
                3,
                "[\n    [1.0, 1.0], # one\n    # Two.\n    [2.0, 2.0],\n    [3.0, 3.0], # three\n    [9.0, 9.0],\n]",
            ),
        ] {
            let mut file = read(list);
            file.insert(&points, at, &point(9.0));
            assert_eq!(file.text(), format!("{head}{longer}\n"));
            file.pull(&points, at);
            assert_eq!(file.text(), format!("{head}{list}\n"));
        }
        // The comments on one that goes go with it, and the others stay.
        for (at, left) in [
            (
                0,
                "[\n    # Two.\n    [2.0, 2.0],\n    [3.0, 3.0], # three\n]",
            ),
            (1, "[\n    [1.0, 1.0], # one\n    [3.0, 3.0], # three\n]"),
            (
                2,
                "[\n    [1.0, 1.0], # one\n    # Two.\n    [2.0, 2.0],\n]",
            ),
        ] {
            let mut file = read(several);
            file.pull(&points, at);
            assert_eq!(file.text(), format!("{head}{left}\n"));
        }
        let mut file = read(several);
        file.insert(&points, 7, &point(9.0));
        file.pull(&points, 7);
        file.pull(&path("roads.4.points"), 0);
        assert_eq!(file.text(), format!("{head}{several}\n"));
    }
}
