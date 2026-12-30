#include <rexx/storage.h>
#include <rexx/errors.h>
#include <stddef.h>
#define A(x) _Static_assert(x, #x)
/* rexx.rs: the RexxMsg fields a host reads and sets */
A(sizeof(struct RexxMsg) == 128);
A(offsetof(struct Message, mn_Length) == 18 && sizeof(((struct Message *)0)->mn_Length) == 2);
A(offsetof(struct RexxMsg, rm_Action) == 28);
A(offsetof(struct RexxMsg, rm_Result1) == 32);
A(offsetof(struct RexxMsg, rm_Result2) == 36);
A(offsetof(struct RexxMsg, rm_Args) == 40);
/* rexx.rs constants */
A(RXFF_RESULT == 1 << 17 && RXCODEMASK == 0xFF000000 && RXCOMM == 0x01000000);
A(RC_OK == 0 && RC_WARN == 5 && RC_ERROR == 10 && RC_FATAL == 20);
