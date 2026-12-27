' Portable-запуск LootTrack без консоли (один процесс LootTrack.exe: HUD + движок).
Set fso = CreateObject("Scripting.FileSystemObject")
root = fso.GetParentFolderName(WScript.ScriptFullName)
ui = root & "\LootTrack.exe"
If Not fso.FileExists(ui) Then
    MsgBox "File not found: " & ui, 48, "LootTrack"
    WScript.Quit 1
End If
cmd = """" & ui & """ --project """ & root & """ --data-dir """ & root & """"
CreateObject("WScript.Shell").Run cmd, 0, False
