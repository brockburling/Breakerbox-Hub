//! What is different between two versions of some settings, and putting
//! exactly that back or doing it again, with everything else left as it is.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One step on the way to a value.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Step {
    Key(String),
    /// The thing in a list whose `0` is `1`: a channel by its serial, a preset by its number.
    Item(String, Value),
    /// By its place, in a list whose things have nothing to tell them apart by.
    At(usize),
}

/// One value that changed. `None` is "not there".
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Op {
    pub path: Vec<Step>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// Where in its list a thing that came or went was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

/// What a list's things are told apart by, where every one has it and no two have the same.
const TOLD_BY: [&str; 3] = ["serial", "id", "name"];

fn told_by(lists: [&[Value]; 2]) -> Option<&'static str> {
    if lists.iter().all(|list| list.is_empty()) {
        return None;
    }
    TOLD_BY.into_iter().find(|field| {
        lists.iter().all(|list| {
            let names: Vec<&Value> = list.iter().filter_map(|thing| thing.get(field)).collect();
            names.len() == list.len() && names.iter().enumerate().all(|(at, name)| !names[..at].contains(name))
        })
    })
}

/// Everything that changed from `before` to `after`.
pub fn between(before: &Value, after: &Value) -> Vec<Op> {
    let mut found = Vec::new();
    look(before, after, &mut Vec::new(), &mut found);
    found
}

fn look(before: &Value, after: &Value, path: &mut Vec<Step>, found: &mut Vec<Op>) {
    if before == after {
        return;
    }
    let whole = |path: &[Step], found: &mut Vec<Op>| found.push(Op { path: path.to_vec(), before: Some(before.clone()), after: Some(after.clone()), at: None });
    match (before, after) {
        (Value::Object(was), Value::Object(is)) => {
            for (key, value) in was {
                path.push(Step::Key(key.clone()));
                match is.get(key) {
                    Some(now) => look(value, now, path, found),
                    None => found.push(Op { path: path.clone(), before: Some(value.clone()), after: None, at: None }),
                }
                path.pop();
            }
            for (key, value) in is.iter().filter(|(key, _)| !was.contains_key(*key)) {
                path.push(Step::Key(key.clone()));
                found.push(Op { path: path.clone(), before: None, after: Some(value.clone()), at: None });
                path.pop();
            }
        }
        (Value::Array(was), Value::Array(is)) => {
            if let Some(field) = told_by([was, is]) {
                let find = |list: &[Value], name: &Value| list.iter().position(|thing| thing.get(field) == Some(name));
                let stayed = |list: &[Value], other: &[Value]| list.iter().filter_map(|thing| thing.get(field)).filter(|name| find(other, name).is_some()).cloned().collect::<Vec<_>>();
                // Put in another order, the list is one value.
                if stayed(was, is) != stayed(is, was) {
                    whole(path, found);
                    return;
                }
                for (at, thing) in was.iter().enumerate() {
                    path.push(Step::Item(field.to_string(), thing[field].clone()));
                    match find(is, &thing[field]) {
                        Some(now) => look(thing, &is[now], path, found),
                        None => found.push(Op { path: path.clone(), before: Some(thing.clone()), after: None, at: Some(at) }),
                    }
                    path.pop();
                }
                for (at, thing) in is.iter().enumerate().filter(|(_, thing)| find(was, &thing[field]).is_none()) {
                    path.push(Step::Item(field.to_string(), thing[field].clone()));
                    found.push(Op { path: path.clone(), before: None, after: Some(thing.clone()), at: Some(at) });
                    path.pop();
                }
                return;
            }
            let apart: Vec<usize> = if was.len() == is.len() { (0..was.len()).filter(|at| was[*at] != is[*at]).collect() } else { Vec::new() };
            match apart.as_slice() {
                [at] if was[*at].is_object() && is[*at].is_object() => {
                    path.push(Step::At(*at));
                    look(&was[*at], &is[*at], path, found);
                    path.pop();
                }
                _ => whole(path, found),
            }
        }
        _ => whole(path, found),
    }
}

/// Puts what changed back (`back`), or does it again. `Err` when what it
/// belongs to isn't there any more; `now` may then be half done, so a
/// copy is handed in.
pub fn apply(now: &mut Value, ops: &[Op], back: bool) -> Result<(), ()> {
    let to = |op: &Op| if back { op.before.clone() } else { op.after.clone() };
    // What goes is taken out first, so what comes finds its old place.
    let mut order: Vec<&Op> = ops.iter().collect();
    order.sort_by_key(|op| (to(op).is_some(), op.at.unwrap_or(0)));
    order.into_iter().try_for_each(|op| put(now, &op.path, to(op), op.at))
}

fn put(now: &mut Value, path: &[Step], to: Option<Value>, at: Option<usize>) -> Result<(), ()> {
    let Some((step, rest)) = path.split_first() else {
        *now = to.ok_or(())?;
        return Ok(());
    };
    let last = rest.is_empty();
    match step {
        Step::Key(key) => {
            let map = now.as_object_mut().ok_or(())?;
            match (last, to) {
                (true, Some(value)) => {
                    map.insert(key.clone(), value);
                    Ok(())
                }
                (true, None) => {
                    map.remove(key);
                    Ok(())
                }
                (false, to) => put(map.get_mut(key).ok_or(())?, rest, to, at),
            }
        }
        Step::Item(field, name) => {
            let list = now.as_array_mut().ok_or(())?;
            let place = list.iter().position(|thing| thing.get(field) == Some(name));
            match (last, to, place) {
                (true, Some(value), Some(place)) => list[place] = value,
                (true, Some(value), None) => list.insert(at.unwrap_or(list.len()).min(list.len()), value),
                (true, None, Some(place)) => {
                    list.remove(place);
                }
                (true, None, None) => {}
                (false, to, place) => return put(&mut list[place.ok_or(())?], rest, to, at),
            }
            Ok(())
        }
        Step::At(place) => put(now.as_array_mut().and_then(|list| list.get_mut(*place)).ok_or(())?, rest, to, at),
    }
}

/// The value at the end of a path.
pub fn at<'a>(root: &'a Value, path: &[Step]) -> Option<&'a Value> {
    path.iter().try_fold(root, |now, step| match step {
        Step::Key(key) => now.get(key),
        Step::Item(field, name) => now.as_array()?.iter().find(|thing| thing.get(field) == Some(name)),
        Step::At(place) => now.get(place),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// There and back again, and nothing else touched.
    fn both_ways(before: Value, after: Value) -> Vec<Op> {
        let ops = between(&before, &after);
        let mut now = after.clone();
        apply(&mut now, &ops, true).unwrap();
        assert_eq!(now, before, "{ops:?}");
        apply(&mut now, &ops, false).unwrap();
        assert_eq!(now, after, "{ops:?}");
        ops
    }

    #[test]
    fn a_change_goes_back_and_forth_and_leaves_the_rest_alone() {
        let channels = |game: u8, music: u8| json!({"on": true, "channels": [{"serial": "A", "name": "Game", "level": game}, {"serial": "B", "name": "Music", "level": music}]});
        let ops = both_ways(channels(60, 100), channels(40, 100));
        assert_eq!(ops.len(), 1);
        // Music was changed since: undoing Game leaves that.
        let mut now = channels(40, 25);
        apply(&mut now, &ops, true).unwrap();
        assert_eq!(now, channels(60, 25));
        // Its channel is gone: nothing to put it back on.
        assert_eq!(apply(&mut json!({"on": true, "channels": []}), &ops, true), Err(()));
    }

    #[test]
    fn things_that_came_went_or_moved_go_back_to_their_places() {
        both_ways(json!([{"id": 1}, {"id": 2}, {"id": 3}]), json!([{"id": 1}, {"id": 3}]));
        both_ways(json!([{"id": 1}, {"id": 2}, {"id": 3}]), json!([{"id": 3}, {"id": 4}]));
        assert_eq!(both_ways(json!([{"name": "A"}, {"name": "B"}]), json!([{"name": "B"}, {"name": "A"}])).len(), 1);
        both_ways(json!([]), json!([{"name": "A"}]));
        both_ways(json!({"a": 1, "b": {"c": 2}}), json!({"b": {"c": 3, "d": null}}));
        both_ways(json!([1, 2, 3]), json!([1, 5]));
        // Two of one name: told apart by nothing, so the list is one value.
        both_ways(json!([{"name": "A", "x": 1}, {"name": "A", "x": 2}]), json!([{"name": "A", "x": 2}]));
        // One effect of a chain changed.
        let ops = both_ways(json!([{"on": true, "what": {"LowCut": {"hz": 80.0}}}, {"on": false, "what": 1}]), json!([{"on": true, "what": {"LowCut": {"hz": 90.0}}}, {"on": false, "what": 1}]));
        assert_eq!(ops[0].path.len(), 4);
        // And of another sort now.
        both_ways(json!([{"on": true, "what": {"LowCut": {"hz": 80.0}}}]), json!([{"on": true, "what": {"Limiter": {"ceiling_db": -1.0}}}]));
    }

    #[test]
    fn it_is_kept_and_read_back() {
        let ops = between(&json!({"list": [{"id": 1, "x": 1.5}]}), &json!({"list": [{"id": 1, "x": 2.5}, {"id": 2}]}));
        assert_eq!(serde_json::from_str::<Vec<Op>>(&serde_json::to_string(&ops).unwrap()).unwrap(), ops);
    }
}
