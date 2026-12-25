# CORE hash benchmarks

Measured commit `8b1d0226588591a484bc457ac611f33afe04c518`
[Run 51801963059](https://github.com/tmreyno/CORE/actions/runs/51801963059)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `8fd077eea5c52a7f4a3a49f955ba63f0a6f3469c` from run 51745254058.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 1660 | 1664 | +0.2% |
| hash_1KB/sha1/1024 | 568 | 573 | +0.9% |
| hash_1KB/sha256/1024 | 597 | 685 | +14.7% |
| hash_1KB/blake3/1024 | 1362 | 749 | -45.0% |
| hash_1KB/xxh3/1024 | 85 | 95 | +11.8% |
| hash_10KB/md5/10240 | 15380 | 16709 | +8.6% |
| hash_10KB/sha1/10240 | 4832 | 4784 | -1.0% |
| hash_10KB/sha256/10240 | 5138 | 5193 | +1.1% |
| hash_10KB/blake3/10240 | 3187 | 2239 | -29.7% |
| hash_10KB/xxh3/10240 | 360 | 416 | +15.6% |
| hash_100KB/md5/102400 | 150373 | 151831 | +1.0% |
| hash_100KB/sha1/102400 | 46875 | 46553 | -0.7% |
| hash_100KB/sha256/102400 | 49160 | 50637 | +3.0% |
| hash_100KB/blake3/102400 | 11564 | 12589 | +8.9% |
| hash_100KB/xxh3/102400 | 3031 | 3939 | +30.0% |
| hash_1MB/md5/1048576 | 1516641 | 1554444 | +2.5% |
| hash_1MB/sha1/1048576 | 481818 | 477343 | -0.9% |
| hash_1MB/sha256/1048576 | 503155 | 520038 | +3.4% |
| hash_1MB/blake3/1048576 | 102561 | 121526 | +18.5% |
| hash_1MB/xxh3/1048576 | 30893 | 35068 | +13.5% |
| hash_10MB/md5/10485760 | 15586867 | 15552067 | -0.2% |
| hash_10MB/sha1/10485760 | 4850863 | 4752147 | -2.0% |
| hash_10MB/sha256/10485760 | 5163319 | 5222830 | +1.2% |
| hash_10MB/blake3/10485760 | 1197579 | 1354858 | +13.1% |
| hash_10MB/xxh3/10485760 | 316083 | 462063 | +46.2% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2433 | 2066 | -15.1% |
| hash_1KB/sha1/1024 | 1574 | 1862 | +18.3% |
| hash_1KB/sha256/1024 | 4112 | 4616 | +12.3% |
| hash_1KB/blake3/1024 | 1685 | 1631 | -3.2% |
| hash_1KB/xxh3/1024 | 113 | 101 | -10.6% |
| hash_10KB/md5/10240 | 18252 | 20542 | +12.5% |
| hash_10KB/sha1/10240 | 13457 | 16171 | +20.2% |
| hash_10KB/sha256/10240 | 33990 | 35424 | +4.2% |
| hash_10KB/blake3/10240 | 7790 | 8715 | +11.9% |
| hash_10KB/xxh3/10240 | 523 | 487 | -6.9% |
| hash_100KB/md5/102400 | 187857 | 183615 | -2.3% |
| hash_100KB/sha1/102400 | 122314 | 113699 | -7.0% |
| hash_100KB/sha256/102400 | 388961 | 322677 | -17.0% |
| hash_100KB/blake3/102400 | 73550 | 62328 | -15.3% |
| hash_100KB/xxh3/102400 | 4633 | 4844 | +4.6% |
| hash_1MB/md5/1048576 | 1798754 | 1788704 | -0.6% |
| hash_1MB/sha1/1048576 | 1124698 | 1155495 | +2.7% |
| hash_1MB/sha256/1048576 | 3542380 | 3424590 | -3.3% |
| hash_1MB/blake3/1048576 | 680268 | 667322 | -1.9% |
| hash_1MB/xxh3/1048576 | 46210 | 44654 | -3.4% |
| hash_10MB/md5/10485760 | 16427632 | 18360604 | +11.8% |
| hash_10MB/sha1/10485760 | 10746187 | 12064675 | +12.3% |
| hash_10MB/sha256/10485760 | 32383510 | 33810937 | +4.4% |
| hash_10MB/blake3/10485760 | 6543901 | 6572007 | +0.4% |
| hash_10MB/xxh3/10485760 | 477665 | 480241 | +0.5% |
