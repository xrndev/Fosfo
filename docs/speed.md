# Speed comparison

![Fosfo next to Stremio and Nuvio: time to the first screen, memory and space on disk](speed.png)

Measured by the Fosfo project on 30 December 2026. The chart shows the median of the five starts below.

| App | First screen (s) | Memory (MB) | Idle CPU (% of one core) | Processes | Disk (MB) |
| --- | --- | --- | --- | --- | --- |
| Fosfo | 0.64, 0.66, 0.64, 0.67, 0.64 | 108, 85, 85, 85, 86 | 0, 0, 0, 0, 0.3 | 1 | 149 |
| Stremio | 1.66, 1.74, 1.76, 1.74, 1.65 | 439, 439, 431, 437, 434 | 0.6, 0.9, 1.6, 0, 2.2 | 9 | 470 |
| Nuvio | 4.29, 4.36, 4.36, 4.23, 4.29 | 398, 405, 398, 401, 401 | 1.6, 0, 0.3, 0.9, 0.3 | 2 | 279 |

## How it was measured

- **Computer:** Ryzen 7 5700X, 16 GB of memory, GeForce RTX 3060 Ti, Windows 11. A browser and other everyday programs were open.
- **Versions:** Fosfo 0.11.0 (release build from the development branch, with the test script feature on), Stremio 5.0.31 and Nuvio 1.1.45.
- **Order:** one app at a time, in a different order each round. A first round, not counted, warmed up the disk cache. First starts after turning on the computer are slower for all three.
- **First screen:** each window was set to 1600 × 900 and captured about every 80 ms. The time is the first capture that already matches at least 75% of the finished screen, so the margin is about 0.1 s.
- **Memory:** private working set of the app and every process it opened, about 20 seconds after starting.
- **Disk:** the installed folder for Stremio and Nuvio, and the program with its video library for Fosfo. User data is not counted. 1 MB is 1024 × 1024 bytes, as Windows shows it.

## What to keep in mind

- Nuvio's first screen is its profile picker, with its entrance animation. Fosfo and Stremio opened straight into the home screen.
- Fosfo used a test profile with its home already saved. Stremio and Nuvio used real, everyday profiles, which may hold more data.
- Idle CPU was close to zero in all three, so it is not in the chart.
- This is one computer. It says nothing about playback, Android or TVs.

Fosfo is not affiliated with Stremio or Nuvio.
