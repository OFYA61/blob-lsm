# Scope
**Goal**: build the storage engine core formats, read and write paths. Have a working LSM-based key-value store.

## Table of Contents
- [Design: MemTable](./design_memtable.md)
- [Design: SSTable](./design_sstable.md)
- [Design: Engine](./design_engine.md)
- [External Crates to Use](./external_crates_to_use.md)

## Acceptance Criteria

- [ ] can write to in memory `MemTable`
- [ ] can read a key's value from the correct data source
- [ ] can scan a range of key values from the correct data sources
- [ ] can freeze active `MemTable` when it exceeds maximum size limit
- [ ] can flush the oldest `MemTable` when max number of `MemTables` are reached
- [ ] allows concurrent reads and writes
- [ ] concurrent writes are not able to trigger the same freeze/flush actions
