# app-packages

The software packages app declares the Installed, Updates and Search categories, selection rules, package actions and launcher choices through `tundra-sdk`. The host supplies package records and supported operations, confirms changes and runs them through the system's package manager. The previous package manager remains available for maintenance such as repository updates and database repair.

F7, F8 and F6 switch categories. F5 queries the current list again, and F4 opens details for the current package. I installs, X removes, U upgrades the selected packages, and A upgrades all packages from the unfiltered Updates list. Batch actions require support from each selected package. A refresh keeps the selection by package ID when the packages still exist. Failed operations retain that selection, and successful or unknown results refresh the current list.

With launcher access, users can add a selected installed package or one from the latest successful installation. The launcher opens with a command when one is found and allows manual entry when the package has no detected command.

Package page text lives in `locales/en-US/packages.ftl` and `locales/zh-CN/packages.ftl`. Add matching `app-packages-*` message IDs and arguments to both files when declaring new actions or messages.

```sh
cargo test --locked -p app-packages
```

## Running the App without Shell

The only dependency is [tundra-sdk](../../crates/sdk). A host registers `app_packages::create` and `app_packages::RESOURCES`. The App compiles its own `catalog.ftl` for its name and description and `packages.ftl` for business messages. An isolated test can supply a language and replace package queries with in-memory results.

```rust
use tundra_sdk::{Effect, Event, Launch, PackageList, PackageScope, ServiceResult, SystemRequest};

app_packages::RESOURCES.with_language("zh-CN", || {
    let mut app = app_packages::create();
    let effects = app.start(Launch::default());
    let [Effect::Request(id, SystemRequest::List { scope: PackageScope::Installed, .. })]
        = effects.as_slice() else { panic!("expected a list request") };
    app.update(Event::Result(*id, ServiceResult::List(PackageList::default())));
    let page = app.page();
    assert!(!page.loading);
    assert_eq!(page.categories[0].label.render_current(), "已安装");
}).unwrap();
```

Use `bash scripts/check-sdk-dependency-boundary.sh` to verify the dependency tree. The App tests never call a native package manager.
