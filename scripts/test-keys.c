/* The scripted release check's key presses (scripts/run-test.sh RELEASE_DLL=1).
 *
 * A release has no code that presses keys (the DLL's `game-tests` feature is
 * off), so this small DLL, built by the test run and never packed, gets a
 * hidden test game from the title screen into the world: the menu confirm
 * key in the game's own window. The file named by CODEX_TEST_KEYS holds how
 * many presses are allowed in all (the save gate); once the script removes
 * it, a press every 2.5 s until <file>.stop exists, 240 s at most.
 */
#include <stdio.h>
#include <stdlib.h>
#include <windows.h>

static BOOL CALLBACK own_window(HWND w, LPARAM out) {
  DWORD pid = 0;
  GetWindowThreadProcessId(w, &pid);
  if (pid != GetCurrentProcessId() || !IsWindowVisible(w)) return TRUE;
  *(HWND *)out = w;
  return FALSE;
}

static void press(void) {
  HWND w = NULL;
  EnumWindows(own_window, (LPARAM)&w);
  if (w) SetForegroundWindow(w);
  INPUT i = {0};
  i.type = INPUT_KEYBOARD;
  i.ki.wVk = 'E';
  i.ki.wScan = (WORD)MapVirtualKeyW('E', MAPVK_VK_TO_VSC);
  i.ki.dwFlags = KEYEVENTF_SCANCODE;
  SendInput(1, &i, sizeof i);
  Sleep(80);
  i.ki.dwFlags |= KEYEVENTF_KEYUP;
  SendInput(1, &i, sizeof i);
}

static DWORD WINAPI keys(LPVOID unused) {
  (void)unused;
  const char *hold = getenv("CODEX_TEST_KEYS");
  if (!hold) return 0;
  char stop[1024];
  snprintf(stop, sizeof stop, "%s.stop", hold);
  int presses = 0;
  DWORD released = 0;
  for (;;) {
    Sleep(2500);
    if (GetFileAttributesA(stop) != INVALID_FILE_ATTRIBUTES) return 0;
    if (GetFileAttributesA(hold) != INVALID_FILE_ATTRIBUTES) {
      int allowed = 0;
      FILE *f = fopen(hold, "r");
      if (f) {
        if (fscanf(f, "%d", &allowed) != 1) allowed = 0;
        fclose(f);
      }
      if (presses < allowed) {
        press();
        presses++;
      }
      continue;
    }
    if (!released) released = GetTickCount();
    if (GetTickCount() - released > 240000) return 0;
    press();
  }
}

BOOL WINAPI DllMain(HINSTANCE dll, DWORD reason, LPVOID reserved) {
  (void)dll;
  (void)reserved;
  if (reason == DLL_PROCESS_ATTACH) CloseHandle(CreateThread(NULL, 0, keys, NULL, 0, NULL));
  return TRUE;
}
