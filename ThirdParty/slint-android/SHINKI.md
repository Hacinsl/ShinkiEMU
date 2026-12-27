# Slint Android input filter

Source: i-slint-backend-android-activity 1.18.1, slint-ui/slint
372cf0ee5577c3dfec309a45e7b778ba4e81b734, internal/backends/android-activity.
Published crate SHA-256: 70d538003a566d7312572ac1435be0704934e46a63d55abdabede513f72332cb.
See LICENSES for upstream licensing.

The only source changes are the thread-local filter in lib.rs and the first
match arm in AndroidWindowAdapter::process_inputs. The stock poll listener
runs after that method drains the queue. Keep controller handling in Manager.
Recheck the hook when updating Slint and drop this patch if an equivalent
pre-dispatch callback becomes available.
