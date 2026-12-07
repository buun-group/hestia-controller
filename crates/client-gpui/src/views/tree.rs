//! A provider's resources as the sidebar's tree: each one straight after its parent, with its depth, and the children
//! of a folded resource left out. Pure, so it is tested without a window.

use std::collections::{HashMap, HashSet};

use hestia_core::{Resource, ResourceId};

/// One row of the tree.
pub struct Row<'a> {
    /// The resource.
    pub resource: &'a Resource,
    /// How many parents it sits under.
    pub depth: u16,
    /// True when it has children, so it can fold.
    pub has_children: bool,
}

/// Each resource's children, by parent id; top-level resources (and any whose parent is missing) under `None`.
type Children<'a> = HashMap<Option<&'a ResourceId>, Vec<&'a Resource>>;

/// The resources depth first. Siblings keep the order the provider sent. A resource whose parent is missing is shown
/// at the top level rather than dropped. `folded` says which resources hide their children; `hidden` which are left
/// out, with everything under them.
pub fn rows<'a>(resources: &'a [Resource], folded: impl Fn(&ResourceId) -> bool, hidden: impl Fn(&ResourceId) -> bool) -> Vec<Row<'a>> {
    let known: HashSet<&ResourceId> = resources.iter().map(|resource| &resource.id).collect();
    let mut children: Children<'a> = HashMap::new();
    for resource in resources {
        let parent = resource.parent.as_ref().filter(|parent| known.contains(parent));
        children.entry(parent).or_default().push(resource);
    }
    let mut ordered = Vec::with_capacity(resources.len());
    let mut stack: Vec<(&Resource, u16)> = children.get(&None).into_iter().flatten().rev().map(|resource| (*resource, 0)).collect();
    while let Some((resource, depth)) = stack.pop() {
        if hidden(&resource.id) {
            continue;
        }
        let kids = children.get(&Some(&resource.id));
        ordered.push(Row { resource, depth, has_children: kids.is_some() });
        if let Some(kids) = kids
            && !folded(&resource.id)
        {
            stack.extend(kids.iter().rev().map(|kid| (*kid, depth + 1)));
        }
    }
    ordered
}

/// The one top-level resource named as its provider is, such as a reporter's machine under the connection named after
/// it. The sidebar shows it as the provider's own row rather than the same name twice.
pub fn same_as_provider<'a>(resources: &'a [Resource], label: &str) -> Option<&'a ResourceId> {
    let known: HashSet<&ResourceId> = resources.iter().map(|resource| &resource.id).collect();
    let mut tops = resources.iter().filter(|resource| resource.parent.as_ref().is_none_or(|parent| !known.contains(parent)));
    let top = tops.next()?;
    (tops.next().is_none() && top.name.trim().eq_ignore_ascii_case(label.trim())).then_some(&top.id)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hestia_core::{Health, ResourceKind};

    use super::*;

    fn resource(local: &str, parent: Option<&str>) -> Resource {
        Resource {
            id: ResourceId::new("p", local),
            parent: parent.map(|parent| ResourceId::new("p", parent)),
            kind: ResourceKind::Port,
            name: local.to_owned(),
            health: Health::Healthy,
            properties: BTreeMap::new(),
            brand: None,
            job: None,
        }
    }

    fn lab() -> [Resource; 4] {
        [resource("gw", None), resource("switch", Some("gw")), resource("lan", Some("gw")), resource("port", Some("switch"))]
    }

    fn names(rows: &[Row<'_>]) -> Vec<(String, u16, bool)> {
        rows.iter().map(|row| (row.resource.name.clone(), row.depth, row.has_children)).collect()
    }

    #[test]
    fn children_follow_their_own_parent() {
        let lab = lab();
        let order = names(&rows(&lab, |_| false, |_| false));
        let want = [("gw", 0, true), ("switch", 1, true), ("port", 2, false), ("lan", 1, false)];
        assert_eq!(order, want.map(|(name, depth, kids)| (name.to_owned(), depth, kids)));
    }

    #[test]
    fn a_hidden_resource_takes_its_children_with_it() {
        let lab = lab();
        let switch = ResourceId::new("p", "switch");
        let order = names(&rows(&lab, |_| false, |id| id == &switch));
        let want = [("gw", 0, true), ("lan", 1, false)];
        assert_eq!(order, want.map(|(name, depth, kids)| (name.to_owned(), depth, kids)));
    }

    #[test]
    fn a_lone_top_named_as_its_provider_stands_for_it() {
        let lab = lab();
        assert_eq!(same_as_provider(&lab, "GW"), Some(&ResourceId::new("p", "gw")));
        assert_eq!(same_as_provider(&lab, "Lab"), None);
        let two = [resource("gw", None), resource("nas", None)];
        assert_eq!(same_as_provider(&two, "gw"), None);
    }

    #[test]
    fn a_folded_resource_hides_its_children() {
        let lab = lab();
        let switch = ResourceId::new("p", "switch");
        let order = names(&rows(&lab, |id| id == &switch, |_| false));
        let want = [("gw", 0, true), ("switch", 1, true), ("lan", 1, false)];
        assert_eq!(order, want.map(|(name, depth, kids)| (name.to_owned(), depth, kids)));
    }
}
