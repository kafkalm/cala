#ifndef CALA_MESH_H
#define CALA_MESH_H

// NUL-terminated UTF-8 JSON. The caller releases each non-null result once.
char * _Nullable cala_mesh_call(const char * _Nonnull input);
void cala_mesh_free(char * _Nonnull output);
#endif
