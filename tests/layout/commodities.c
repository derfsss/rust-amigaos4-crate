#include <libraries/commodities.h>
#include <stddef.h>
#define A(x) _Static_assert(x, #x)
/* commodities.rs: struct NewBroker */
A(sizeof(struct NewBroker) == 26);
A(offsetof(struct NewBroker, nb_Version) == 0);
A(offsetof(struct NewBroker, nb_Name) == 2);
A(offsetof(struct NewBroker, nb_Title) == 6);
A(offsetof(struct NewBroker, nb_Descr) == 10);
A(offsetof(struct NewBroker, nb_Unique) == 14);
A(offsetof(struct NewBroker, nb_Flags) == 16);
A(offsetof(struct NewBroker, nb_Pri) == 18);
A(offsetof(struct NewBroker, nb_Port) == 20);
A(offsetof(struct NewBroker, nb_ReservedChannel) == 24);
/* commodities.rs constants */
A(NB_VERSION == 5 && NBU_UNIQUE == 1 && NBU_NOTIFY == 2 && COF_SHOW_HIDE == 1 << 2);
A(CX_FILTER == 1 && CX_SEND == 3 && CX_TRANSLATE == 5);
A(CXM_IEVENT == 1 << 5 && CXM_COMMAND == 1 << 6);
A(CXCMD_DISABLE == 15 && CXCMD_ENABLE == 17 && CXCMD_APPEAR == 19 && CXCMD_DISAPPEAR == 21);
A(CXCMD_KILL == 23 && CXCMD_UNIQUE == 25 && CXCMD_LIST_CHG == 27);
A(CBERR_DUP == 2 && COERR_BADFILTER == 4);
A(CMDE_OK == 0 && CMDE_NOBROKER == -1 && CMDE_NOMEM == -3);
