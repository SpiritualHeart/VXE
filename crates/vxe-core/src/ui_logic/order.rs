//! 把「可见子集的新顺序」写回完整列表。
//!
//! 设备页/总览页会把 `absent` 的设备过滤掉再渲染，所以拖拽拿到的是**可见项的下标**，
//! 不能直接拿去操作完整列表（有隐藏设备时两个下标体系会错位）。这里按 id 把可见项
//! 排好序，再填回它们在完整列表里原来的槽位，隐藏项原地不动。

use std::collections::{HashMap, HashSet};

/// 列表项的标识接口。
pub trait Identified {
    fn id(&self) -> &str;
}

impl Identified for String {
    fn id(&self) -> &str {
        self
    }
}

impl Identified for &str {
    fn id(&self) -> &str {
        self
    }
}

/// 按 `order`（可见项 id 的新顺序）重排 `list`；不在 `order` 里的项保持原槽位。
///
/// 与 TS 一致：
/// - `order` 里不存在的 id 被滤掉，不会让后续槽位整体错位、出现重复项；
/// - 列表里重复 id 时按「最后一个」为准（TS `new Map` 同语义）；
/// - 槽位填不满时保留原项（防御性）。
pub fn reorder_subset<T, S>(list: &[T], order: &[S]) -> Vec<T>
where
    T: Identified + Clone,
    S: AsRef<str>,
{
    let wanted: HashSet<&str> = order.iter().map(|id| id.as_ref()).collect();
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (index, item) in list.iter().enumerate() {
        if wanted.contains(item.id()) {
            by_id.insert(item.id(), index);
        }
    }
    let resolved: Vec<&str> = order
        .iter()
        .map(|id| id.as_ref())
        .filter(|id| by_id.contains_key(*id))
        .collect();

    let mut cursor = 0usize;
    list.iter()
        .map(|item| {
            if !wanted.contains(item.id()) {
                return item.clone();
            }
            let next = resolved
                .get(cursor)
                .and_then(|id| by_id.get(*id))
                .map(|index| list[*index].clone());
            cursor += 1;
            next.unwrap_or_else(|| item.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Item {
        id: String,
    }

    impl Item {
        fn new(id: &str) -> Self {
            Self { id: id.to_owned() }
        }
    }

    impl Identified for Item {
        fn id(&self) -> &str {
            &self.id
        }
    }

    fn list(ids: &[&str]) -> Vec<Item> {
        ids.iter().map(|id| Item::new(id)).collect()
    }

    fn ids(items: &[Item]) -> Vec<String> {
        items.iter().map(|item| item.id.clone()).collect()
    }

    fn run(list_ids: &[&str], order: &[&str]) -> Vec<String> {
        ids(&reorder_subset(&list(list_ids), order))
    }

    #[test]
    fn move_within_visible_list() {
        // 可见项 [a,b,c] 把 a 从 0 拖到 2
        assert_eq!(run(&["a", "b", "c"], &["b", "c", "a"]), ["b", "c", "a"]);
        // 反过来把 c 拖到 0
        assert_eq!(run(&["a", "b", "c"], &["c", "a", "b"]), ["c", "a", "b"]);
    }

    #[test]
    fn no_op_order() {
        assert_eq!(run(&["a", "b", "c"], &["a", "b", "c"]), ["a", "b", "c"]);
        assert_eq!(run(&["a", "b", "c"], &[]), ["a", "b", "c"]);
        assert_eq!(run(&[], &["a"]), Vec::<String>::new());
    }

    #[test]
    fn hidden_slots_stay_in_place() {
        // 完整列表 [a,b,c,d,e]，可见项是 a/c/e（b、d 被过滤）
        // 可见项顺序改为 e/c/a → 回填到槽位 0/2/4，b、d 原地不动
        assert_eq!(
            run(&["a", "b", "c", "d", "e"], &["e", "c", "a"]),
            ["e", "b", "c", "d", "a"]
        );
        // 只重排部分可见项
        assert_eq!(
            run(&["a", "b", "c", "d"], &["c", "a"]),
            ["c", "b", "a", "d"]
        );
        // 隐藏项排在首尾时同样不动
        assert_eq!(
            run(&["x", "a", "b", "y"], &["b", "a"]),
            ["x", "b", "a", "y"]
        );
    }

    #[test]
    fn unknown_ids_are_dropped() {
        // 坏 id 被滤掉，不会让槽位错位
        assert_eq!(run(&["a", "b", "c"], &["zzz", "c", "a"]), ["c", "b", "a"]);
        assert_eq!(run(&["a", "b"], &["missing"]), ["a", "b"]);
        // 只有一个已知 id 的顺序表
        assert_eq!(run(&["a", "b", "c"], &["c"]), ["a", "b", "c"]);
    }

    #[test]
    fn duplicate_ids_keep_last() {
        let items = list(&["a", "a", "b"]);
        let out = reorder_subset(&items, &["a", "b"]);
        // by_id 取最后一个 a（idx1）：槽位 0 填 a、槽位 1 轮到 b、槽位 2 无剩余 → 原项
        assert_eq!(ids(&out), ["a", "b", "b"]);
    }

    #[test]
    fn works_on_plain_strings() {
        let items = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let out = reorder_subset(&items, &["b", "a", "c"]);
        assert_eq!(out, ["b", "a", "c"]);
    }
}
