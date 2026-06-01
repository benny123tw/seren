## ADDED Requirements

### Requirement: Import local wallpaper sources

The system SHALL import supported image files from a user-selected file or folder path into the wallpaper inbox. The system MUST keep scanning after individual files fail.

#### Scenario: Import a folder with mixed files

- **WHEN** the user imports a folder containing supported images, unsupported files, unreadable files, and duplicate images
- **THEN** the system returns import counts for discovered, created, duplicate, unsupported, and failed files
- **THEN** supported non-duplicate images appear in the inbox
- **THEN** unsupported and unreadable files do not create accepted wallpapers

##### Example: Mixed folder counts

- **GIVEN** a folder contains `a.jpg`, `b.png`, `notes.txt`, `broken.jpg`, and `copy-of-a.jpg`
- **WHEN** the user imports the folder
- **THEN** the result reports discovered=5, created=2, duplicate=1, unsupported=1, failed=1

### Requirement: Maintain explicit inbox review state

The system SHALL assign newly imported wallpaper items the `inbox` status until the user accepts or rejects them. The system MUST NOT include inbox items in accepted library results.

#### Scenario: New import waits for review

- **WHEN** a supported image is imported successfully
- **THEN** the imported item has status `inbox`
- **THEN** accepted library browsing excludes the imported item until acceptance

### Requirement: Accept and reject inbox items

The system SHALL allow users to accept or reject inbox wallpaper items. Accepting an item MUST move it to the accepted library with assigned tags and collections. Rejecting an item MUST preserve enough metadata to avoid treating the same file as a new item without user intent.

#### Scenario: Accept an inbox item

- **WHEN** the user accepts an inbox item with tags `calm` and `dark` and collection `Focus`
- **THEN** the item status becomes `accepted`
- **THEN** the item appears in accepted library results
- **THEN** the item is associated with both tags and the collection

#### Scenario: Reject an inbox item

- **WHEN** the user rejects an inbox item with reason `too busy`
- **THEN** the item status becomes `rejected`
- **THEN** the item is hidden from inbox and accepted library results
- **THEN** a later import of the same file hash does not create a separate new item by default

### Requirement: Persist wallpaper metadata

The system SHALL persist metadata for every imported wallpaper item, including dimensions, aspect ratio, source kind, source path when available, managed asset path when copied, thumbnail path, dominant colors, content hash, perceptual hash, duplicate group id when detected, quality flags, timestamps, last applied timestamp, and use count.

#### Scenario: Inspect imported metadata

- **WHEN** the user views an imported wallpaper item
- **THEN** the system returns the stored metadata for that item
- **THEN** the metadata remains available after application restart

### Requirement: Detect duplicates and quality flags

The system SHALL mark exact duplicates and near duplicates with a `duplicate` quality flag and duplicate group id. The system SHALL mark images that cannot satisfy baseline wallpaper quality with specific quality flags.

#### Scenario: Duplicate is flagged for review

- **WHEN** the user imports an image whose content hash or perceptual hash matches an existing item
- **THEN** the imported item is associated with the existing duplicate group
- **THEN** the imported item has quality flag `duplicate`
- **THEN** no existing wallpaper file is deleted automatically

#### Scenario: Low quality image is flagged

- **WHEN** the user imports an image below 1920x1080 pixels
- **THEN** the item has quality flag `too-small`
- **THEN** the item remains available for user review

### Requirement: Manage atmosphere tags

The system SHALL allow users to create and reuse tags with kind `atmosphere`, `technical`, or `custom`. Tag names MUST be unique after case-insensitive normalization.

#### Scenario: Reuse existing tag

- **WHEN** the user assigns tag names `Calm` and `calm` during separate accept operations
- **THEN** both wallpapers reference one normalized tag record named `calm`

### Requirement: Manage wallpaper collections

The system SHALL allow users to create, update, and delete collections. Deleting a collection MUST NOT delete wallpaper files or wallpaper records.

#### Scenario: Delete a collection

- **WHEN** the user deletes collection `Evening`
- **THEN** the collection is removed from library filters
- **THEN** wallpapers formerly in `Evening` remain accepted wallpapers

### Requirement: Browse and filter accepted wallpapers

The system SHALL return accepted wallpapers filtered by tags, collections, quality flags, aspect ratio, text query, and recency when those filter values are provided. Results MUST exclude rejected and inbox items.

#### Scenario: Filter by atmosphere tag and collection

- **WHEN** the user filters accepted wallpapers by tag `calm` and collection `Focus`
- **THEN** the system returns accepted wallpapers that match both the tag and collection
- **THEN** the system excludes inbox and rejected wallpapers even when they match the tag name or source folder

##### Example: Combined filters

| Wallpaper | Status | Tags | Collections | Included |
| ----- | ----- | ----- | ----- | ----- |
| A | accepted | calm,dark | Focus | yes |
| B | accepted | calm | Evening | no |
| C | inbox | calm,dark | Focus | no |
| D | rejected | calm,dark | Focus | no |
