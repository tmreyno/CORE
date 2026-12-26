# CORE hash benchmarks

Measured commit `8157a240198bcae953ec9d48e25c5fd5aed3e126`
[Run 51926287702](https://github.com/tmreyno/CORE/actions/runs/51926287702)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `6d103afe66bb5873d2a6399b34ebd5ed9e1b29d1` from run 51919719343.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2177 | 1596 | -26.7% |
| hash_1KB/sha1/1024 | 758 | 535 | -29.4% |
| hash_1KB/sha256/1024 | 830 | 573 | -31.0% |
| hash_1KB/blake3/1024 | 1218 | 1334 | +9.5% |
| hash_1KB/xxh3/1024 | 113 | 69 | -38.9% |
| hash_10KB/md5/10240 | 19821 | 14254 | -28.1% |
| hash_10KB/sha1/10240 | 6192 | 4718 | -23.8% |
| hash_10KB/sha256/10240 | 6609 | 4994 | -24.4% |
| hash_10KB/blake3/10240 | 3415 | 3066 | -10.2% |
| hash_10KB/xxh3/10240 | 463 | 317 | -31.5% |
| hash_100KB/md5/102400 | 196295 | 148540 | -24.3% |
| hash_100KB/sha1/102400 | 60434 | 46596 | -22.9% |
| hash_100KB/sha256/102400 | 64421 | 49110 | -23.8% |
| hash_100KB/blake3/102400 | 24765 | 11321 | -54.3% |
| hash_100KB/xxh3/102400 | 3920 | 2785 | -29.0% |
| hash_1MB/md5/1048576 | 2009437 | 1449961 | -27.8% |
| hash_1MB/sha1/1048576 | 618184 | 457565 | -26.0% |
| hash_1MB/sha256/1048576 | 659807 | 481203 | -27.1% |
| hash_1MB/blake3/1048576 | 116267 | 41163 | -64.6% |
| hash_1MB/xxh3/1048576 | 40740 | 28889 | -29.1% |
| hash_10MB/md5/10485760 | 20100207 | 14838281 | -26.2% |
| hash_10MB/sha1/10485760 | 6185096 | 4766536 | -22.9% |
| hash_10MB/sha256/10485760 | 6593057 | 4805404 | -27.1% |
| hash_10MB/blake3/10485760 | 1083166 | 364283 | -66.4% |
| hash_10MB/xxh3/10485760 | 404696 | 288865 | -28.6% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2352 | 2475 | +5.2% |
| hash_1KB/sha1/1024 | 1344 | 1501 | +11.7% |
| hash_1KB/sha256/1024 | 4018 | 4325 | +7.6% |
| hash_1KB/blake3/1024 | 1662 | 1533 | -7.8% |
| hash_1KB/xxh3/1024 | 89 | 105 | +18.0% |
| hash_10KB/md5/10240 | 17713 | 21985 | +24.1% |
| hash_10KB/sha1/10240 | 11362 | 13038 | +14.8% |
| hash_10KB/sha256/10240 | 32155 | 32279 | +0.4% |
| hash_10KB/blake3/10240 | 8836 | 9621 | +8.9% |
| hash_10KB/xxh3/10240 | 386 | 465 | +20.5% |
| hash_100KB/md5/102400 | 207891 | 176735 | -15.0% |
| hash_100KB/sha1/102400 | 112779 | 108188 | -4.1% |
| hash_100KB/sha256/102400 | 342062 | 326328 | -4.6% |
| hash_100KB/blake3/102400 | 65454 | 62636 | -4.3% |
| hash_100KB/xxh3/102400 | 3583 | 3155 | -11.9% |
| hash_1MB/md5/1048576 | 1917019 | 1723208 | -10.1% |
| hash_1MB/sha1/1048576 | 1333641 | 1241008 | -6.9% |
| hash_1MB/sha256/1048576 | 4520031 | 3346686 | -26.0% |
| hash_1MB/blake3/1048576 | 353416 | 259372 | -26.6% |
| hash_1MB/xxh3/1048576 | 44095 | 33764 | -23.4% |
| hash_10MB/md5/10485760 | 18303416 | 17857791 | -2.4% |
| hash_10MB/sha1/10485760 | 11990317 | 12684137 | +5.8% |
| hash_10MB/sha256/10485760 | 41546125 | 37598072 | -9.5% |
| hash_10MB/blake3/10485760 | 3065310 | 2727894 | -11.0% |
| hash_10MB/xxh3/10485760 | 501667 | 435686 | -13.2% |
