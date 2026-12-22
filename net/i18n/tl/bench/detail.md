### Linux x86_64

#### Linux x86_64 · 4 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 22,056.6 | tokio | 18,252.3 | 0.8 |
| net/tcp_conn_rate | hio | 91,496.9 | monoio | 78,629.5 | 0.9 |
| net/tcp_echo_64b | hio-throughput | 14,916.4 | compio | 14,599.6 | 1 |
| net/tcp_echo_mesh | hio | 36,736.9 | - | - | - |
| net/tcp_echo_multi_64 | hio | 856,351.8 | std | 730,667 | 0.9 |
| net/tcp_pipe_64k | hio | 31,846,925 | compio | 21,447,751 | 0.7 |
| net/tcp_proxy_4k | hio | 199,284.4 | monoio | 32,576.9 | 0.2 |
| net/udp_batch_64 | hio | 434,881.4 | std | 603,764.9 | 1.4 |
| net/udp_managed_64 | hio-managed | 406,843.9 | - | - | - |
| net/udp_pingpong | hio | 12,482.9 | monoio | 11,597.2 | 0.9 |
| net/uds_echo_64k | hio | 13,264,020 | monoio | 14,205,968 | 1.1 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/tcp_conn_rate | hio | 105,181.8 | tokio | 68,126.3 | 0.6 |
| net/tcp_echo_64b | hio-lowmem | 45,212 | tokio | 9,857.6 | 0.2 |
| net/tcp_echo_mesh | hio | 77,975.2 | - | - | - |
| net/tcp_echo_multi_64 | hio | 419,697.4 | std | 183,974.2 | 0.4 |
| net/tcp_pipe_64k | hio | 22,314,731 | std | 23,667,186 | 1.1 |
| net/tcp_proxy_4k | hio | 102,224.1 | tokio | 23,116.5 | 0.2 |
| net/udp_batch_64 | hio | 507,193.3 | std | 350,403.7 | 0.7 |
| net/udp_managed_64 | hio-managed | 248,751 | - | - | - |
| net/udp_pingpong | hio | 41,265.3 | monoio | 9,111 | 0.2 |
| net/uds_echo_64k | hio | 13,893,724 | monoio | 11,440,362 | 0.8 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 23,583.2 | tokio | 22,889.8 | 1 |
| net/tcp_conn_rate | hio | 110,188.5 | tokio | 111,798.7 | 1 |
| net/tcp_echo_64b | hio-napi | 15,776.1 | tokio | 17,922.1 | 1.1 |
| net/tcp_echo_mesh | hio | 1,072,995.7 | - | - | - |
| net/tcp_echo_multi_64 | hio | 1,332,089.5 | compio | 1,217,977 | 0.9 |
| net/tcp_pipe_64k | hio | 41,314,183 | monoio | 34,527,984 | 0.8 |
| net/tcp_proxy_4k | hio | 786,079 | tokio | 40,651.8 | 0.1 |
| net/udp_batch_64 | hio | 555,742.3 | smol | 677,283.6 | 1.2 |
| net/udp_managed_64 | hio-classic | 1,537,588.4 | - | - | - |
| net/udp_pingpong | hio | 13,376.2 | monoio | 13,601.9 | 1 |
| net/uds_echo_64k | hio | 17,655,222 | monoio | 18,204,323 | 1 |

#### Linux x86_64 · 4 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/tcp_conn_rate | hio | 86,331.3 | std | 59,504.4 | 0.7 |
| net/tcp_echo_64b | hio-latency | 33,382.3 | tokio | 8,657.6 | 0.3 |
| net/tcp_echo_mesh | hio | 23,925.8 | - | - | - |
| net/tcp_echo_multi_64 | hio | 303,484.4 | std | 224,529.6 | 0.7 |
| net/tcp_pipe_64k | hio | 22,498,488 | std | 20,083,757 | 0.9 |
| net/tcp_proxy_4k | hio | 84,911.1 | tokio | 20,416.4 | 0.2 |
| net/udp_batch_64 | hio | 512,592 | std | 257,597.6 | 0.5 |
| net/udp_managed_64 | hio-managed | 190,629.1 | - | - | - |
| net/udp_pingpong | hio | 31,842.9 | tokio | 7,828 | 0.2 |
| net/uds_echo_64k | hio | 10,016,570 | smol | 16,087,021 | 1.6 |

#### Linux x86_64 · 8 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/tcp_conn_rate | hio | 67,652 | monoio | 67,050.9 | 1 |
| net/tcp_echo_64b | hio-napi | 10,101.6 | monoio | 9,788.1 | 1 |
| net/tcp_echo_mesh | hio | 76,601.7 | - | - | - |
| net/tcp_echo_multi_64 | hio | 586,094.7 | std | 169,399.3 | 0.3 |
| net/tcp_pipe_64k | hio | 21,880,855 | monoio | 21,254,139 | 1 |
| net/tcp_proxy_4k | hio | 24,907.6 | monoio | 23,710.2 | 1 |
| net/udp_batch_64 | hio | 388,127.2 | std | 388,431.8 | 1 |
| net/udp_managed_64 | hio-managed | 282,815.4 | - | - | - |
| net/udp_pingpong | hio | 9,274.7 | monoio | 8,557.8 | 0.9 |
| net/uds_echo_64k | hio | 11,448,812 | monoio | 11,071,594 | 1 |

### Linux aarch64

#### Linux aarch64 · 6 core

Event reactor: io_uring. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 36,257.3 | tokio | 35,856.2 | 1 |
| net/tcp_conn_rate | hio | 129,323.9 | smol | 152,933.1 | 1.2 |
| net/tcp_echo_64b | hio-lowmem | 45,784.4 | compio | 22,506.5 | 0.5 |
| net/tcp_echo_mesh | hio | 836,958 | - | - | - |
| net/tcp_echo_multi_64 | hio | 3,656,456.7 | monoio | 2,117,940.1 | 0.6 |
| net/tcp_pipe_64k | hio | 42,853,478 | compio | 28,256,397 | 0.7 |
| net/tcp_proxy_4k | hio | 799,300.9 | compio | 42,699.1 | 0.1 |
| net/udp_batch_64 | hio | 603,232 | smol | 716,858.5 | 1.2 |
| net/udp_managed_64 | hio-managed | 835,062.3 | - | - | - |
| net/udp_pingpong | hio | 14,438 | monoio | 19,258 | 1.3 |
| net/uds_echo_64k | hio | 18,244,250 | monoio | 17,087,006 | 0.9 |

#### Linux aarch64 · 1 core

Event reactor: epoll. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 207,822.8 | tokio | 202,921.7 | 1 |
| net/tcp_conn_rate | hio | 959,072.1 | std | 759,907.5 | 0.8 |
| net/tcp_echo_64b | hio-throughput | 177,961.4 | std | 189,084.4 | 1.1 |
| net/tcp_echo_mesh | hio | 248,992.4 | - | - | - |
| net/tcp_echo_multi_64 | hio | 15,291,632 | tokio | 64,395,625 | 4.2 |
| net/tcp_pipe_64k | hio | 217,137,031 | std | 158,247,604 | 0.7 |
| net/tcp_proxy_4k | hio | 393,545.7 | std | 418,695.3 | 1.1 |
| net/udp_batch_64 | hio | 7,064,847.4 | tokio | 8,585,720.5 | 1.2 |
| net/udp_managed_64 | hio-classic | 4,545,625 | - | - | - |
| net/udp_pingpong | hio | 160,161.4 | std | 170,901.2 | 1.1 |
| net/uds_echo_64k | hio | 80,882,396 | std | 80,159,688 | 1 |

### macOS aarch64

#### macOS aarch64 · 12 core

Event reactor: kqueue. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/tcp_conn_rate | hio | 76,738.2 | std | 66,834.2 | 0.9 |
| net/tcp_echo_64b | hio-lowmem | 21,394.2 | std | 20,306.3 | 0.9 |
| net/tcp_echo_mesh | hio | 51,635.5 | - | - | - |
| net/tcp_echo_multi_64 | hio | 312,557.8 | tokio | 477,669 | 1.5 |
| net/tcp_pipe_64k | hio | 8,833,250 | std | 8,707,917 | 1 |
| net/tcp_proxy_4k | hio | 49,050.1 | std | 42,393.7 | 0.9 |
| net/udp_batch_64 | hio | 581,533 | std | 492,040.8 | 0.8 |
| net/udp_managed_64 | hio-classic | 267,877.1 | - | - | - |
| net/udp_pingpong | hio | 27,757 | std | 23,530.3 | 0.8 |
| net/uds_echo_64k | hio | 18,310,834 | tokio | 15,689,791 | 0.9 |

#### macOS aarch64 · 12 core

Event reactor: kqueue. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 22,982.2 | tokio | 22,120.5 | 1 |
| net/tcp_conn_rate | hio | 93,480 | std | 66,101.3 | 0.7 |
| net/tcp_echo_64b | hio-lowmem | 22,049.9 | std | 20,532.4 | 0.9 |
| net/tcp_echo_mesh | hio | 52,801.1 | - | - | - |
| net/tcp_echo_multi_64 | hio | 612,077 | std | 740,876.2 | 1.2 |
| net/tcp_pipe_64k | hio | 10,171,459 | tokio | 12,405,459 | 1.2 |
| net/tcp_proxy_4k | hio | 46,570.6 | std | 42,376.3 | 0.9 |
| net/udp_batch_64 | hio | 820,617.6 | std | 785,511.9 | 1 |
| net/udp_managed_64 | hio-classic | 386,942.5 | - | - | - |
| net/udp_pingpong | hio | 61,416 | std | 26,251.4 | 0.4 |
| net/uds_echo_64k | hio | 5,452,625 | tokio | 16,707,208 | 3.1 |

### Windows x86_64

#### Windows x86_64 · 8 core

Event reactor: iocp. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 36,792.9 | tokio | 42,445.2 | 1.2 |
| net/tcp_conn_rate | hio | 524,398.1 | std | 520,202.3 | 1 |
| net/tcp_echo_64b | hio-latency | 29,808.1 | smol | 37,493.6 | 1.3 |
| net/tcp_echo_mesh | hio | 63,652.8 | - | - | - |
| net/tcp_echo_multi_64 | hio | 1,360,065.3 | smol | 6,368,781.3 | 4.7 |
| net/tcp_pipe_64k | hio | 33,705,400 | std | 35,389,100 | 1 |
| net/tcp_proxy_4k | hio | 77,010.5 | compio | 82,506.9 | 1.1 |
| net/udp_batch_64 | hio | 1,076,430.8 | smol | 1,126,130.8 | 1 |
| net/udp_managed_64 | hio-managed | 497,366.7 | - | - | - |
| net/udp_pingpong | hio | 32,179.5 | smol | 24,956.4 | 0.8 |

### Windows aarch64

#### Windows aarch64 · 8 core

Event reactor: iocp. Yunit ng oras ng pagkakamit: nanosecond (ns); ratio ng pagsusukat = katamtam na oras ng pagkakamit ng kompetitor / katamtam na oras ng pagkakamit ng hio.

| Talanghalinan | Pinakamabilis na implementasyon ng hio | Katamtam na oras ng pagkakamit ng hio | Pinakamainam na kompetitor | Katamtam na oras ng pagkakamit ng kompetitor | Ratio ng pagsusukat |
| --- | --- | ---: | --- | ---: | ---: |
| net/idle_wake | hio | 141,661.1 | tokio | 189,069.5 | 1.3 |
| net/tcp_conn_rate | hio | 1,100,584.1 | std | 564,675.8 | 0.5 |
| net/tcp_echo_64b | hio-latency | 125,102 | std | 91,517 | 0.7 |
| net/tcp_echo_mesh | hio | 55,301 | - | - | - |
| net/tcp_echo_multi_64 | hio | 4,142,795 | std | 1,795,296.9 | 0.4 |
| net/tcp_pipe_64k | hio | 206,716,800 | std | 118,699,700 | 0.6 |
| net/tcp_proxy_4k | hio | 273,816.9 | std | 127,312.2 | 0.5 |
| net/udp_batch_64 | hio | 2,474,678.9 | std | 2,223,660 | 0.9 |
| net/udp_managed_64 | hio-managed | 1,796,043.5 | - | - | - |
| net/udp_pingpong | hio | 153,766.2 | std | 117,104.8 | 0.8 |
