//! The numbers of a vehicle file as groups of rows, and where to find them again in the file.

use toml::{Table, Value};

/// A step from the whole file towards a value.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Key(String),
    At(usize),
}

/// A number, a switch or a word, or a short list of them, written on one line of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub path: Vec<Step>,
}

/// The name of the group of the keys outside any table.
pub const GENERAL: &str = "general";
/// The table of the paints of a vehicle, each of which is a table of its own.
pub const PAINTS: &str = "paints";

/// What says which of its shapes an obstacle has.
pub const KIND: &str = "kind";

/// A table of the file, one of several with the same name, or the keys outside any table.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub path: Vec<Step>,
    pub rows: Vec<Row>,
}

fn is_plain(value: &Value) -> bool {
    !matches!(value, Value::Table(_) | Value::Array(_))
}

/// The name of something inside something else.
fn inside(outer: &str, name: &str) -> String {
    if outer.is_empty() {
        name.to_owned()
    } else {
        format!("{outer} › {name}")
    }
}

fn gather(value: &Value, name: String, path: Vec<Step>, rows: &mut Vec<Row>) {
    let then = |step| path.iter().cloned().chain([step]).collect();
    match value {
        Value::Table(table) => {
            for (key, value) in table {
                gather(
                    value,
                    inside(&name, key),
                    then(Step::Key(key.clone())),
                    rows,
                );
            }
        }
        Value::Array(list) if !list.iter().all(is_plain) => {
            for (at, value) in list.iter().enumerate() {
                let name = format!("{name} {}", at + 1).trim_start().to_owned();
                gather(value, name, then(Step::At(at)), rows);
            }
        }
        _ => rows.push(Row { name, path }),
    }
}

/// All the rows of a file, in its order.
pub fn groups(file: &Table) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut group = |name: String, value: &Value, path: Vec<Step>| {
        let mut rows = Vec::new();
        gather(value, String::new(), path.clone(), &mut rows);
        // What one of several is cannot be changed: its heading says it.
        if let Some(Step::At(_)) = path.last() {
            rows.retain(|row| row.name != KIND);
        }
        groups.push(Group { name, path, rows });
    };
    // They stand before the first table, and go in one group without a path of its own.
    let is_table = |value: &Value| match value {
        Value::Array(list) => !list.is_empty() && list.iter().all(Value::is_table),
        value => value.is_table(),
    };
    let loose = file.iter().filter(|(_, value)| !is_table(value));
    let loose: Table = loose.map(|(k, v)| (k.clone(), v.clone())).collect();
    if !loose.is_empty() {
        group(GENERAL.into(), &Value::Table(loose), Vec::new());
    }
    for (key, value) in file.iter().filter(|(_, value)| is_table(value)) {
        let path = vec![Step::Key(key.clone())];
        match value {
            Value::Array(list) => {
                for (at, value) in list.iter().enumerate() {
                    let path = [path.clone(), vec![Step::At(at)]].concat();
                    group(format!("{key} {}", at + 1), value, path);
                }
            }
            Value::Table(paints) if key == PAINTS => {
                for (name, value) in paints {
                    let path = [path.clone(), vec![Step::Key(name.clone())]].concat();
                    group(name.clone(), value, path);
                }
            }
            _ => group(key.clone(), value, path),
        }
    }
    groups
}

/// The value of a row.
pub fn value<'a>(file: &'a Table, path: &[Step]) -> Option<&'a Value> {
    let (Step::Key(first), rest) = path.split_first()? else {
        return None;
    };
    rest.iter()
        .try_fold(file.get(first)?, |value, step| match step {
            Step::Key(key) => value.get(key),
            Step::At(at) => value.get(at),
        })
}

/// The same, to be changed.
pub fn value_mut<'a>(file: &'a mut Table, path: &[Step]) -> Option<&'a mut Value> {
    let (Step::Key(first), rest) = path.split_first()? else {
        return None;
    };
    rest.iter()
        .try_fold(file.get_mut(first)?, |value, step| match step {
            Step::Key(key) => value.get_mut(key),
            Step::At(at) => value.get_mut(at),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "
        [body]
        mass = 1200.0
        half_extents = [0.85, 0.35, 1.9]
        [engine]
        torque = [[900, 180], [2000, 250]]
        [[axles]]
        position = -1.2
        [axles.suspension]
        travel = 0.2
        [[axles]]
        position = 1.3
        steered = false
    ";

    #[test]
    fn a_file_is_shown_in_its_own_order_one_line_for_each_of_its_lines() {
        let file: Table = toml::from_str(FILE).unwrap();
        let shown: Vec<_> = groups(&file)
            .into_iter()
            .map(|g| {
                let rows: Vec<_> = g.rows.into_iter().map(|r| r.name).collect();
                format!("{}: {}", g.name, rows.join(", "))
            })
            .collect();
        assert_eq!(
            shown,
            [
                "body: mass, half_extents",
                "engine: torque 1, torque 2",
                "axles 1: position, suspension › travel",
                "axles 2: position, steered",
            ]
        );
    }

    #[test]
    fn keys_outside_any_table_are_one_group() {
        let file: Table =
            toml::from_str("hour = 10.0\nsize = [1.0, 2.0]\n[sea]\nclear = 6.0").unwrap();
        let groups = groups(&file);
        let names: Vec<_> = groups.iter().map(|g| (&*g.name, g.rows.len())).collect();
        assert_eq!(names, [(GENERAL, 2), ("sea", 1)]);
        assert_eq!(
            value(&file, &groups[0].rows[0].path),
            Some(&Value::Float(10.0))
        );
    }

    #[test]
    fn every_row_finds_its_value_and_only_that_is_changed() {
        let file: Table = toml::from_str(FILE).unwrap();
        for group in groups(&file) {
            for row in group.rows {
                let mut changed = file.clone();
                *value_mut(&mut changed, &row.path).expect("a value") = Value::Boolean(true);
                assert_eq!(value(&changed, &row.path), Some(&Value::Boolean(true)));
                *value_mut(&mut changed, &row.path).unwrap() =
                    value(&file, &row.path).unwrap().clone();
                assert_eq!(changed, file);
            }
        }
    }
}
