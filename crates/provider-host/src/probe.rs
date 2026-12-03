//! What the adapter runs on the machine: one POSIX shell script that prints each source under a `@@name` line, so one
//! login (or one local process) reads everything. It only reads: files under `/proc` and `/sys`, `df`, and, when they
//! are there, `nvidia-smi` and `docker stats`. A missing tool prints nothing and the section stays empty.

/// The script. `timeout` keeps a stuck Docker from holding the poll.
pub const SCRIPT: &str = r#"
echo @@host; hostname; (. /etc/os-release 2>/dev/null; echo "$PRETTY_NAME"); uname -r; (. /etc/os-release 2>/dev/null; echo "$ID")
echo @@cpus; nproc 2>/dev/null || getconf _NPROCESSORS_ONLN
echo @@stat; head -n 1 /proc/stat
echo @@mem; cat /proc/meminfo
echo @@load; cat /proc/loadavg
echo @@uptime; cat /proc/uptime
echo @@df; df -P -B1 -x tmpfs -x devtmpfs -x overlay -x squashfs -x efivarfs 2>/dev/null
echo @@net; cat /proc/net/dev
echo @@temp; cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null
echo @@gpu; nvidia-smi --query-gpu=name,utilization.gpu,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits 2>/dev/null
echo @@docker; timeout 8 docker stats --no-stream --format '{{json .}}' 2>/dev/null
echo @@started; ids=$(timeout 8 docker ps -q 2>/dev/null); [ -n "$ids" ] && timeout 8 docker inspect --format '{{.Name}} {{.State.StartedAt}}' $ids 2>/dev/null
echo @@end
"#;

/// The most the script's output may be, in bytes: a machine with hundreds of containers still fits.
pub const OUTPUT_LIMIT: usize = 512 * 1024;
