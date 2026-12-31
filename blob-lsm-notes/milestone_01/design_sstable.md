# Design: SSTable
The on disk storage for flushed `MemTables`. All `SSTables` are read-only.

## On Disk Format

### Data-Block
Contains a set of key-value pair items. The block itself will have 3 separate sections in the following order stored as a stream of bytes:
1. `Data Section`
2. `Offset Section`
3. `Footer`

#### Section: Data
The data sections contains sorted by key key-value entries. Given the nature of a data-block, it's highly likely that the prefixes of the keys will have overlapping prefixes with the first key on the block. This can help save some space on disk. Each key-value entry will have the following structure:

| Field              | Size                  | Purpose                                   |
| ------------------ | --------------------- | ----------------------------------------- |
| key overlap length | u16                   | length of the shared prefix in bytes      |
| rest key length    | u16                   | length of the post shared prefix in bytes |
| key                | rest key length bytes | contents post shared prefix in bytes      |
| value length       | value length bytes    | length of the value                       |
| value              | size of value         | contains the value                        |

The first key of the block will always have the following values given it's key $K$ and value $V$:
- $keyOverlapLength = 0$
- $restKeyLength = len(K)$
- $key=K$
- $valueLength = len(V)$
- $value = V$

#### Section: Offset
A stream of unsigned 16 bit integers that point towards the offset at which each key-value entry starts at. This stream can be used to iterate over the entries.

#### Section: Footer
The footer will only contain a single unsigned 16-bit integer, which denotes the number of entries that are stored inside the `Data Section`.

#### Invariants
- the number of key-value entries in the [data section](#section-data) must be equal to the value stored in the [footer section](#section-footer)
- the number of the offset entries in the [offset section](#section-offset) must be equal to the value stored in the [footer section](#section-footer)
- the number of key-value entries in the [data section](#section-data) must fit in a unsigned 16-bit integer 
- the number of the offset entries in the [offset section](#section-offset) must fit in a unsigned 16-bit integer
- the offset entries in the [offset section](#section-offset) must all point to a unique key-value entry in the [data section](#section-data)
- the key-value items in the [data section](#section-data) must be sorted in increasing order by the keys
- the block size must fit on a unsigned 16-bit integer

### SSTable
The `SSTable` will contain multiple [Data Block's](#data-block). The table itself will have 3 sections in the following order stored as a stream of bytes:
1. `Block Section`
2. `Meta Section`
3. `Bloom Section`

#### Section: Block
Contains the blocks themselves sorted by their first key value.

#### Section: Meta
Contains the index for the blocks located in the [block section](#section-block), referred as **meta blocks** . The index consists of a stream of bytes representing the meta blocks followed by the offset of where the meta blocks are
stored as a 4-bit unsigned integer. A meta block has the following format

| Field            | Size                     | Purpose                                  |
| ---------------- | ------------------------ | ---------------------------------------- |
| offset           | u32                      | the offset of the datablock              |
| first key length | u16                      | the length of the first key of the block |
| first key        | size of first key length | the first key of the block               |
| last key length  | u16                      | the length of the last key of the block  |
| last key         | size of last key length  | the last key of the block                |

#### Section: Bloom
A bloom filter to help answer the question "Is the key $K$ possibly present inside of this SSTable?". The bloom section will consist of the bloom bytes followed by the value `k` (the number of bytes to check per key)
and the offset of the bloom bytes start as an unsigned 32-bit integer.

#### Invariants
- the data blocks in the [block section](#section-block) must be sorted based on their first keys
- the data blocks in the [block section](#section-block) must **not** have intersecting key intervals
- the [meta section](#section-meta) must contain 1 **meta block** per data block in the [block section](#section-block)
- the **meta blocks** in the [meta section](#section-meta) **must** contain unique offsets, first keys and last keys 
- the bloom filter in the [bloom section](#section-bloom) **must** tell if a key is **not** on the SSTable
