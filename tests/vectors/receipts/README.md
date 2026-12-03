# Receipt test vectors (Patch 14)

Everything here is synthetic. No real authority, case or person is involved.

| File | What it is |
| --- | --- |
| `evidence.txt` | A 45-byte text file. SHA-256 `94123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4`. |
| `evidence.tsq.hex` | The RFC 3161 request for that hash, written by `openssl ts -query -data evidence.txt -sha256 -no_nonce -cert`. Nancy's own request builder must produce these exact 59 bytes. |
| `evidence.tsr.hex` | A **granted** response to that request, from a throwaway authority made with `openssl ts -reply`. It states 2026-12-02T02:08:41Z. |
| `rejected.tsr.hex` | A **rejected** response (status 2), as OpenSSL wrote it when its serial file was empty. |
| `pending.ots.hex`, `bitcoin.ots.hex`, `both.ots.hex` | OpenTimestamps proofs for the same file, written with python-opentimestamps 0.5.0 and read back with `ots info` (client 0.8.0). Pending (a calendar promise), Bitcoin (block 123456) and both. The calendar and the block are invented; the Bitcoin one does **not** verify against the real chain. |
| `test-ca.crt`, `test-tsa.crt` | The throwaway authority's certificates (`CN=Nancy synthetic test ... (not a real authority)`), valid for a hundred years. Public by nature. |

The `.hex` files are the binary files as one line of lowercase hex, so the patch that adds them is
plain text. A test turns them back into bytes.

The private keys of the throwaway authority were deleted when these were made. To check the
granted response by hand:

    xxd -r -p evidence.tsr.hex > evidence.tsr
    openssl ts -verify -data evidence.txt -in evidence.tsr -CAfile test-ca.crt

`openssl` prints `Verification: OK`. Change one byte of `evidence.txt` and it prints
`message imprint mismatch`.

Tests that need a response for some *other* hash (a ledger head, a statement) make a new throwaway
authority at run time with `openssl`, and skip themselves if `openssl` is not installed.
