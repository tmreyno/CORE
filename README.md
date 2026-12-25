# CORE hash benchmarks

Measured commit `25757e64f4c871c3556ee1daf443feeac2065b85`
[Run 51812139475](https://github.com/tmreyno/CORE/actions/runs/51812139475)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `8b1d0226588591a484bc457ac611f33afe04c518` from run 51801963059.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1664 | 1784 | +7.2% |
| hash_1KB/sha1/1024 | 573 | 603 | +5.2% |
| hash_1KB/sha256/1024 | 685 | 659 | -3.8% |
| hash_1KB/blake3/1024 | 749 | 798 | +6.5% |
| hash_1KB/xxh3/1024 | 95 | 105 | +10.5% |
| hash_10KB/md5/10240 | 16709 | 16512 | -1.2% |
| hash_10KB/sha1/10240 | 4784 | 5096 | +6.5% |
| hash_10KB/sha256/10240 | 5193 | 5564 | +7.1% |
| hash_10KB/blake3/10240 | 2239 | 2379 | +6.3% |
| hash_10KB/xxh3/10240 | 416 | 444 | +6.7% |
| hash_100KB/md5/102400 | 151831 | 163294 | +7.5% |
| hash_100KB/sha1/102400 | 46553 | 49659 | +6.7% |
| hash_100KB/sha256/102400 | 50637 | 54333 | +7.3% |
| hash_100KB/blake3/102400 | 12589 | 13537 | +7.5% |
| hash_100KB/xxh3/102400 | 3939 | 3780 | -4.0% |
| hash_1MB/md5/1048576 | 1554444 | 1672983 | +7.6% |
| hash_1MB/sha1/1048576 | 477343 | 507875 | +6.4% |
| hash_1MB/sha256/1048576 | 520038 | 556190 | +7.0% |
| hash_1MB/blake3/1048576 | 121526 | 130426 | +7.3% |
| hash_1MB/xxh3/1048576 | 35068 | 37850 | +7.9% |
| hash_10MB/md5/10485760 | 15552067 | 16703367 | +7.4% |
| hash_10MB/sha1/10485760 | 4752147 | 5119112 | +7.7% |
| hash_10MB/sha256/10485760 | 5222830 | 5588662 | +7.0% |
| hash_10MB/blake3/10485760 | 1354858 | 1432648 | +5.7% |
| hash_10MB/xxh3/10485760 | 462063 | 465292 | +0.7% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2066 | 2540 | +22.9% |
| hash_1KB/sha1/1024 | 1862 | 1905 | +2.3% |
| hash_1KB/sha256/1024 | 4616 | 4305 | -6.7% |
| hash_1KB/blake3/1024 | 1631 | 1650 | +1.2% |
| hash_1KB/xxh3/1024 | 101 | 122 | +20.8% |
| hash_10KB/md5/10240 | 20542 | 21781 | +6.0% |
| hash_10KB/sha1/10240 | 16171 | 13909 | -14.0% |
| hash_10KB/sha256/10240 | 35424 | 47918 | +35.3% |
| hash_10KB/blake3/10240 | 8715 | 10242 | +17.5% |
| hash_10KB/xxh3/10240 | 487 | 526 | +8.0% |
| hash_100KB/md5/102400 | 183615 | 184150 | +0.3% |
| hash_100KB/sha1/102400 | 113699 | 126055 | +10.9% |
| hash_100KB/sha256/102400 | 322677 | 362561 | +12.4% |
| hash_100KB/blake3/102400 | 62328 | 76427 | +22.6% |
| hash_100KB/xxh3/102400 | 4844 | 5701 | +17.7% |
| hash_1MB/md5/1048576 | 1788704 | 2026361 | +13.3% |
| hash_1MB/sha1/1048576 | 1155495 | 1348997 | +16.7% |
| hash_1MB/sha256/1048576 | 3424590 | 3562796 | +4.0% |
| hash_1MB/blake3/1048576 | 667322 | 695936 | +4.3% |
| hash_1MB/xxh3/1048576 | 44654 | 48345 | +8.3% |
| hash_10MB/md5/10485760 | 18360604 | 19788770 | +7.8% |
| hash_10MB/sha1/10485760 | 12064675 | 12750255 | +5.7% |
| hash_10MB/sha256/10485760 | 33810937 | 36681250 | +8.5% |
| hash_10MB/blake3/10485760 | 6572007 | 7074484 | +7.6% |
| hash_10MB/xxh3/10485760 | 480241 | 528102 | +10.0% |
