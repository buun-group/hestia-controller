//! Whole-provider behaviour: the tree is well formed, and actions change what the provider reports.

use hestia_core::{Action, ActionId, Health, Provider, ProviderError, ResourceId};

use crate::{MockProvider, Profile};

fn lab(profile: Profile) -> MockProvider {
    MockProvider::new("lab", "Lab", profile)
}

#[tokio::test]
async fn every_parent_comes_before_its_children() -> Result<(), ProviderError> {
    for profile in [Profile::Network, Profile::Storage, Profile::Compute] {
        let inventory = lab(profile).inventory().await?;
        for (index, resource) in inventory.resources.iter().enumerate() {
            if let Some(parent) = &resource.parent {
                let before = inventory.resources[..index].iter().any(|earlier| &earlier.id == parent);
                assert!(before, "{} appears before its parent {parent}", resource.id);
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn shutting_down_a_vm_stops_it_and_offers_start() -> Result<(), ProviderError> {
    let provider = lab(Profile::Compute);
    let vm = ResourceId::new("lab", "vm/101");
    provider.execute(Action { resource: vm.clone(), action: ActionId("shutdown".into()) }).await?;

    let inventory = provider.inventory().await?;
    let health = inventory.resources.iter().find(|resource| resource.id == vm).map(|resource| resource.health);
    assert_eq!(health, Some(Health::Stopped));
    let offered = provider.actions(&vm).await?;
    assert_eq!(offered.iter().map(|spec| spec.id.0.as_str()).collect::<Vec<_>>(), ["start"]);
    Ok(())
}

#[tokio::test]
async fn an_action_the_resource_does_not_offer_is_refused() {
    let provider = lab(Profile::Storage);
    let disk = ResourceId::new("lab", "disk/1");
    let outcome = provider.execute(Action { resource: disk, action: ActionId("format".into()) }).await;
    assert!(matches!(outcome, Err(ProviderError::UnknownAction { .. })));
}

#[test]
fn profiles_parse_from_config_names() {
    assert_eq!(Profile::parse("storage"), Some(Profile::Storage));
    assert_eq!(Profile::parse("printer"), None);
}
