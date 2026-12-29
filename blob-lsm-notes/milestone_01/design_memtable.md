# Design: MemTable
Responsible for storing the in-memory key-value pairs that are yet to be flushed on disk. We'll use a skip-map as the in memory representation with an implementation that allows for concurrent writes.

## Skip-map
A **skip-map** is a data structure based on a **skip-list** - a sorted linked list with multiple express-lane layers that enabled $O(log(n))$ search, insert, and delete operations.

## Invariants
- the values must be stored in sorted order based on their keys
- must not allow removal of entries from the list, a removal must get marked with an empty value acting as a tombstone
- a write must overide an existing value if the key already exists
