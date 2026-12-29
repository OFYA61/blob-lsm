Responsible for storing the in-memory key-value pairs that are yet to be flushed on disk. We'll use a skip-map as the in memory representation. Only the newest one is writable, the rest are read-only.
## Skip-map
A **skip-map** is a data structure based on a **skip-list** - a sorted linked list with multiple express-lane layers that enabled $O(log(n))$ search, insert, and delete operations.
## Invariants