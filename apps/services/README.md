# app-services

Opening a service requests its details and can open the matching log or prepare a service draft. A single row shows the recommended start or stop action. Batch operations preserve every selected service identity.

Changing the view forwards only the selected service scope to the next query. The host keeps inspection data and authorization separate.

Run `cargo test --locked -p app-services` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers service commands and batch selection. The listed keys come from the same action declarations as the command buttons.
