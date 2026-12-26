# CORE hash benchmarks

Measured commit `6d103afe66bb5873d2a6399b34ebd5ed9e1b29d1`
[Run 51919719343](https://github.com/tmreyno/CORE/actions/runs/51919719343)
· [Main history](https://tmreyno.github.io/CORE/)

Main baseline `c57f22c35191a108825ce83f5aa2b77992690d11` from run 51918490068.
Lower times are faster. Slowdowns above 50% trigger a warning.

## ubuntu-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2304 | 2177 | -5.5% |
| hash_1KB/sha1/1024 | 793 | 758 | -4.4% |
| hash_1KB/sha256/1024 | 914 | 830 | -9.2% |
| hash_1KB/blake3/1024 | 1023 | 1218 | +19.1% |
| hash_1KB/xxh3/1024 | 103 | 113 | +9.7% |
| hash_10KB/md5/10240 | 21202 | 19821 | -6.5% |
| hash_10KB/sha1/10240 | 6526 | 6192 | -5.1% |
| hash_10KB/sha256/10240 | 7171 | 6609 | -7.8% |
| hash_10KB/blake3/10240 | 3093 | 3415 | +10.4% |
| hash_10KB/xxh3/10240 | 520 | 463 | -11.0% |
| hash_100KB/md5/102400 | 209941 | 196295 | -6.5% |
| hash_100KB/sha1/102400 | 63936 | 60434 | -5.5% |
| hash_100KB/sha256/102400 | 70255 | 64421 | -8.3% |
| hash_100KB/blake3/102400 | 17295 | 24765 | +43.2% |
| hash_100KB/xxh3/102400 | 4736 | 3920 | -17.2% |
| hash_1MB/md5/1048576 | 2153422 | 2009437 | -6.7% |
| hash_1MB/sha1/1048576 | 650814 | 618184 | -5.0% |
| hash_1MB/sha256/1048576 | 713107 | 659807 | -7.5% |
| hash_1MB/blake3/1048576 | 92501 | 116267 | +25.7% |
| hash_1MB/xxh3/1048576 | 48080 | 40740 | -15.3% |
| hash_10MB/md5/10485760 | 21587667 | 20100207 | -6.9% |
| hash_10MB/sha1/10485760 | 6581997 | 6185096 | -6.0% |
| hash_10MB/sha256/10485760 | 7201942 | 6593057 | -8.5% |
| hash_10MB/blake3/10485760 | 867880 | 1083166 | +24.8% |
| hash_10MB/xxh3/10485760 | 528232 | 404696 | -23.4% |

## macos-latest — 25 measurements compared, 0 warnings

| Benchmark | Baseline ns/iter | Current ns/iter | Change |
| --- | ---: | ---: | ---: |
| hash_1KB/md5/1024 | 2384 | 2352 | -1.3% |
| hash_1KB/sha1/1024 | 1595 | 1344 | -15.7% |
| hash_1KB/sha256/1024 | 5437 | 4018 | -26.1% |
| hash_1KB/blake3/1024 | 2302 | 1662 | -27.8% |
| hash_1KB/xxh3/1024 | 146 | 89 | -39.0% |
| hash_10KB/md5/10240 | 20838 | 17713 | -15.0% |
| hash_10KB/sha1/10240 | 13624 | 11362 | -16.6% |
| hash_10KB/sha256/10240 | 42670 | 32155 | -24.6% |
| hash_10KB/blake3/10240 | 9478 | 8836 | -6.8% |
| hash_10KB/xxh3/10240 | 452 | 386 | -14.6% |
| hash_100KB/md5/102400 | 201455 | 207891 | +3.2% |
| hash_100KB/sha1/102400 | 154051 | 112779 | -26.8% |
| hash_100KB/sha256/102400 | 385640 | 342062 | -11.3% |
| hash_100KB/blake3/102400 | 72029 | 65454 | -9.1% |
| hash_100KB/xxh3/102400 | 4980 | 3583 | -28.1% |
| hash_1MB/md5/1048576 | 2056631 | 1917019 | -6.8% |
| hash_1MB/sha1/1048576 | 1375275 | 1333641 | -3.0% |
| hash_1MB/sha256/1048576 | 3881236 | 4520031 | +16.5% |
| hash_1MB/blake3/1048576 | 280366 | 353416 | +26.1% |
| hash_1MB/xxh3/1048576 | 37898 | 44095 | +16.4% |
| hash_10MB/md5/10485760 | 20768986 | 18303416 | -11.9% |
| hash_10MB/sha1/10485760 | 13918041 | 11990317 | -13.9% |
| hash_10MB/sha256/10485760 | 36623208 | 41546125 | +13.4% |
| hash_10MB/blake3/10485760 | 2873307 | 3065310 | +6.7% |
| hash_10MB/xxh3/10485760 | 389902 | 501667 | +28.7% |
