# app-packages

The list factory returns an SDK instance. The host dispatches its first query once, after it attaches the registered services.

The software packages app builds the categories, package records, details, actions and launcher choices from the native fields supplied through `tundra-sdk`. The host keeps native identities and rechecks targets, session permissions and supported operations before confirming and running changes.

The category list and host adapter share [operation rules](src/operations.rs) for category IDs, available actions, messages and confirmation labels through the SDK package service contract. Launcher choices use the same target names as package confirmations. Whole-system upgrades keep their explicit wording. The operation risk notice and configuration title come from the same application, including after a language change.

The configuration page declares which actions open Sources or Conflicts and whether each one needs a specific package record. The host checks that request against the declaration, then rechecks the record identity, enabled action and values in the new process.

On supported systems, E refreshes software sources. F3 opens Conflicts from Installed, Status from Updates or Sources from Search. Sources opens the source editor, Conflicts compares the current file with a preserved copy, and Status reports locks and offers database checks or repairs. Source or conflict edits start with a fresh read and a comparison of the target and action. They use the existing configuration editor with its own review and authorization before saving. Opening a draft never counts as a successful write.

F7, F8 and F6 switch categories. F5 queries the current list again, and F4 opens details for the current package. I installs, X removes, U upgrades the selected packages, and A upgrades all packages from the unfiltered Updates list. Batch actions require support from each selected package. A refresh keeps the selection by package ID when the packages still exist. Failed operations retain that selection, and successful or unknown results refresh the current list.

With launcher access, users can add a selected installed package or one from the latest successful installation. The launcher opens with a command when one is found and allows manual entry when the package has no detected command.

Package page text lives in `locales/en-US/packages.ftl` and `locales/zh-CN/packages.ftl`. Add matching `app-packages-*` message IDs and arguments to both files when declaring new actions or messages.

```sh
cargo test --locked -p app-packages
```

## Running the App without Shell

The only dependency is [tundra-sdk](../../crates/sdk). A host registers `app_packages::create` and `app_packages::RESOURCES`. The App compiles its own `catalog.ftl` for its name and description and `packages.ftl` for business messages. An isolated test can supply a language and replace package queries with in-memory results.

```rust
use tundra_sdk::{App, Effect, Event, Instance, Launch, PackageList, PackageScope, ServiceResult, SystemRequest};

app_packages::RESOURCES.with_language("zh-CN", || {
    let (mut app, effects) = Instance::launch(app_packages::create, Launch::default());
    let [Effect::Request(id, SystemRequest::List { scope: PackageScope::Installed, .. })]
        = effects.as_slice() else { panic!("expected a list request") };
    app.update(Event::Result(*id, ServiceResult::List(PackageList::default())));
    let page = app.page();
    assert!(!page.loading);
    assert_eq!(page.categories[0].label.render_current(), "已安装");
}).unwrap();
```

[The headless test](tests/headless.rs) reads the public SDK page and displays the selected record’s details beside or below the list. It also reverses the order of the actions. Two packages share a display name. Both arrangements must disable the pinned update and request removal of the same package exactly once. An in-memory service returns success, cancellation, failure and a late reply. Run `cargo test --locked -p app-packages --test headless`.

Use `bash scripts/check-sdk-dependency-boundary.sh` to verify the dependency tree. The App tests never call a native package manager.
