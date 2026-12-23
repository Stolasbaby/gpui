"""Observe the process commit high-water mark on Windows, independently of RSS."""

from ctypes import (Structure, WinDLL, byref, c_int, c_longlong, c_size_t,
                    c_ulong, c_ulonglong, c_void_p, sizeof, WinError)
import subprocess


class Limits(Structure):
    _fields_ = [('PerProcessUserTimeLimit', c_longlong), ('PerJobUserTimeLimit', c_longlong),
                ('LimitFlags', c_ulong), ('MinimumWorkingSetSize', c_size_t),
                ('MaximumWorkingSetSize', c_size_t), ('ActiveProcessLimit', c_ulong),
                ('Affinity', c_size_t), ('PriorityClass', c_ulong), ('SchedulingClass', c_ulong)]


class Extended(Structure):
    _fields_ = [('BasicLimitInformation', Limits), ('IoInfo', c_ulonglong * 6),
                ('ProcessMemoryLimit', c_size_t), ('JobMemoryLimit', c_size_t),
                ('PeakProcessMemoryUsed', c_size_t), ('PeakJobMemoryUsed', c_size_t)]


kernel = WinDLL('kernel32', use_last_error=True)
kernel.CreateJobObjectW.argtypes = [c_void_p, c_void_p]
kernel.CreateJobObjectW.restype = c_void_p
kernel.AssignProcessToJobObject.argtypes = [c_void_p, c_void_p]
kernel.QueryInformationJobObject.argtypes = [c_void_p, c_int, c_void_p, c_ulong, c_void_p]
kernel.CloseHandle.argtypes = [c_void_p]


def launch(command, *, cwd, env, timeout):
    job = kernel.CreateJobObjectW(None, None)
    if not job:
        raise WinError()
    try:
        with subprocess.Popen(command, cwd=cwd, env=env, stderr=subprocess.PIPE) as child:
            try:
                if not kernel.AssignProcessToJobObject(job, int(child._handle)):
                    raise WinError()
                _, stderr = child.communicate(timeout=timeout)
            except BaseException:
                child.kill()
                child.communicate()
                raise
            info = Extended()
            # JobObjectExtendedLimitInformation. The job has no configured limits.
            if not kernel.QueryInformationJobObject(job, 9, byref(info), sizeof(info), None):
                raise WinError()
            return subprocess.CompletedProcess(command, child.returncode, stderr=stderr), info.PeakProcessMemoryUsed
    finally:
        kernel.CloseHandle(job)
