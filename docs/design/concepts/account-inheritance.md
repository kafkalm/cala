# User / Space accounts — concept v1

Status: proposed, awaiting visual review. Backend-independent design.

## Screens

- `user-accounts-v1.png`: User account library, grouped by Code Agent, Feishu and Slack. Multiple accounts per service; show identity, connection state and number of Spaces using it.
- `space-accounts-v1.png`: Space selects accounts from User and manages local additions/overrides.

## Behavior

- **All from User** follows all current and future User accounts. **Choose** follows only selected accounts; selecting none is valid.
- Inherited accounts are references, not disconnected copies. User changes flow to Spaces that inherit the setting.
- Customizing an inherited setting creates a Space override. Unchanged settings continue inheriting. Row menu offers reset to User configuration.
- A Space-local connection stays local until **Save to User**. Publishing promotes the same account to the User library and this Space then references it; do not duplicate it.
- **Update User** publishes a customized setting to its existing User source. Show changed values and affected Spaces before applying; unaffected overrides remain in place. Never expose credential values in this comparison.
- Account identity/authentication is distinct from Space-specific routing, channels, permissions and defaults. Publishing an account does not silently copy all Space behavior to other Spaces.
- Selecting an account makes it available in the Space; it does not mean every account is the default Agent. Project-level Agent/model choices remain separate.
- Space inclusion switches apply immediately, with failure rollback. No global Save button for the list.
- One Connect entry per page. Add an account in the current scope, then optionally publish upward.

## Visual constraints

Keep the continuous sidebar/topbar shell, Quiet Tide near-white liquid glass, graphite monospace and existing handwritten Cala wordmark. Stage colors remain on the board. Existing lower-left theme/language controls are not redesigned by these concepts.

## Generation

Generated with built-in imagegen. Prompt set: User library grouped by provider, identities/status/Space usage in compact glass rows; Space page with All/Choose inheritance, per-account inclusion and explicit local publishing/update actions. Final refinement removes the duplicate Connect action and uses periwinkle active switches. Account names, subscription tiers and connection states are illustrative.
