"""Direct macOS footprint sampling for the desktop benchmarks."""
import ctypes

LIB = ctypes.CDLL("/usr/lib/libproc.dylib")


def footprint(pid):
    # macOS SDK sys/resource.h, rusage_info_v0. Calling /usr/bin/footprint
    # separately for each PID would miss short-lived WebContent processes.
    info = (ctypes.c_uint64 * 12)()
    if LIB.proc_pid_rusage(pid, 0, ctypes.byref(info)) == 0:
        return info[9]  # ri_phys_footprint, bytes
    return None
