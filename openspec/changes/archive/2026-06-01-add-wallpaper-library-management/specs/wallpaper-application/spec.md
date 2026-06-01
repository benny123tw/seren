## ADDED Requirements

### Requirement: Apply accepted wallpaper manually

The system SHALL allow users to apply an accepted wallpaper to the desktop manually. The system MUST NOT apply inbox or rejected wallpaper items.

#### Scenario: Apply an accepted wallpaper

- **WHEN** the user applies an accepted wallpaper
- **THEN** the system requests the platform wallpaper adapter to set that wallpaper for all displays
- **THEN** the system records a usage history entry for the wallpaper
- **THEN** the wallpaper use count increments by one
- **THEN** the wallpaper last applied timestamp is updated

#### Scenario: Reject application for non-accepted item

- **WHEN** the user attempts to apply an inbox or rejected wallpaper
- **THEN** the system returns error code `not-accepted`
- **THEN** no usage history entry is recorded
- **THEN** the wallpaper use count remains unchanged

### Requirement: Persist usage history

The system SHALL persist every successful manual wallpaper application as a usage history entry. Usage history entries MUST include wallpaper id, applied timestamp, display target, platform result, and previous wallpaper reference when the platform provides one.

#### Scenario: List newest usage first

- **WHEN** the user opens usage history after applying wallpapers A, B, and C in that order
- **THEN** the system returns C, B, and A in newest-first order

##### Example: History ordering

| Applied order | Wallpaper | Expected history position |
| ----- | ----- | ----- |
| 1 | A | 3 |
| 2 | B | 2 |
| 3 | C | 1 |

### Requirement: Surface platform application failures

The system SHALL return a typed error when the platform adapter cannot set the desktop wallpaper. Failed applications MUST NOT create usage history entries or increment use counts.

#### Scenario: Platform adapter fails

- **WHEN** the platform adapter returns an operating system error while applying an accepted wallpaper
- **THEN** the system returns a stable error code and human-readable message
- **THEN** no usage history entry is recorded
- **THEN** the wallpaper use count remains unchanged

### Requirement: Keep application platform boundary stable

The system SHALL expose wallpaper application through a platform-neutral command contract. Operating-system-specific details MUST remain behind the wallpaper adapter boundary.

#### Scenario: Unsupported platform

- **WHEN** the user applies an accepted wallpaper on an unsupported platform
- **THEN** the system returns error code `platform-unsupported`
- **THEN** no usage history entry is recorded
- **THEN** the accepted wallpaper remains unchanged
