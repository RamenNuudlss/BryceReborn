break *0x10019430
commands
silent
printf "F ??0CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bd90
commands
silent
printf "F ??0CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c150
commands
silent
printf "F ??0CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d440
commands
silent
printf "F ??0CDiscardEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009430
commands
silent
printf "F ??0CExSysCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10011350
commands
silent
printf "F ??0CFoParms %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100630c0
commands
silent
printf "F ??0CGradCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007ab0
commands
silent
printf "F ??0CHolder %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10063480
commands
silent
printf "F ??0CImCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10082640
commands
silent
printf "F ??0CIxColor %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10082d40
commands
silent
printf "F ??0CIxColor %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10082b00
commands
silent
printf "F ??0CIxColor %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10083d70
commands
silent
printf "F ??0CIxImage %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100843a0
commands
silent
printf "F ??0CIxImage %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10084110
commands
silent
printf "F ??0CIxImage %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001fde0
commands
silent
printf "F ??0CIxString %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001ef10
commands
silent
printf "F ??0CIxText %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001f4b0
commands
silent
printf "F ??0CIxText %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001f310
commands
silent
printf "F ??0CIxText %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001f890
commands
silent
printf "F ??0CIxTextLocal %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001fb40
commands
silent
printf "F ??0CIxTextLocal %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009e60
commands
silent
printf "F ??0CKnownEntry %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009d00
commands
silent
printf "F ??0CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009cc0
commands
silent
printf "F ??0CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009950
commands
silent
printf "F ??0CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009910
commands
silent
printf "F ??0CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009f40
commands
silent
printf "F ??0CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025f40
commands
silent
printf "F ??0CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029670
commands
silent
printf "F ??0CSgCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cab0
commands
silent
printf "F ??0CSmNavigator %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c970
commands
silent
printf "F ??0CSmScanner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100085e0
commands
silent
printf "F ??0CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100293f0
commands
silent
printf "F ??0CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a460
commands
silent
printf "F ??0CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a300
commands
silent
printf "F ??0CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008090
commands
silent
printf "F ??0CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cf50
commands
silent
printf "F ??0CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009220
commands
silent
printf "F ??0CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d950
commands
silent
printf "F ??0CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d980
commands
silent
printf "F ??0CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d920
commands
silent
printf "F ??0CStCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002da90
commands
silent
printf "F ??0CStScanner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100082d0
commands
silent
printf "F ??0CSuCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1000a430
commands
silent
printf "F ??0CSymTabCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10019620
commands
silent
printf "F ??1CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c180
commands
silent
printf "F ??1CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009da0
commands
silent
printf "F ??1CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009a80
commands
silent
printf "F ??1CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10026670
commands
silent
printf "F ??1CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029560
commands
silent
printf "F ??1CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a430
commands
silent
printf "F ??1CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cf90
commands
silent
printf "F ??1CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d9c0
commands
silent
printf "F ??1CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bde0
commands
silent
printf "F ??4CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100099f0
commands
silent
printf "F ??4CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009f90
commands
silent
printf "F ??4CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008700
commands
silent
printf "F ??4CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a4a0
commands
silent
printf "F ??4CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100080b0
commands
silent
printf "F ??4CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009290
commands
silent
printf "F ??4CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100d111c
commands
silent
printf "F ??_C@_0BP@NIKE@CSpoolSys?3?5illegal?5operator?$DN?$CI?$CJ?$A %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100d10f8
commands
silent
printf "F ??_C@_0CE@BLEG@CSpoolSys?3?5illegal?5copy?5construc@ %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100d2028
commands
silent
printf "F ??_C@_0DF@MEHJ@CCmSystem?3?3Swap?$CI?$CJ?3?5illegal?5call?5@ %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100d1ff0
commands
silent
printf "F ??_C@_0DH@KGAN@CCmSystem?3?3Resize?$CI?$CJ?3?5illegal?5cal@ %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001be20
commands
silent
printf "F ??_FCCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008620
commands
silent
printf "F ??_FCSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a80
commands
silent
printf "F ??_FCSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cc00
commands
silent
printf "F ?AccessTimeSortP@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100266e0
commands
silent
printf "F ?AddResEntry@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100240e0
commands
silent
printf "F ?AddToKTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100245c0
commands
silent
printf "F ?AddToLIt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a210
commands
silent
printf "F ?Allocate@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017610
commands
silent
printf "F ?AllocateE@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b1d0
commands
silent
printf "F ?AllocateEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c8e0
commands
silent
printf "F ?Attach@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c930
commands
silent
printf "F ?Attach_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10003d80
commands
silent
printf "F ?AutoDelete@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079c0
commands
silent
printf "F ?AutoFree@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079e0
commands
silent
printf "F ?AutoPreserve@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10010b80
commands
silent
printf "F ?BytesPerUnit@CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a4f0
commands
silent
printf "F ?CanBePurged@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a2e0
commands
silent
printf "F ?ClearLink@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001a2f0
commands
silent
printf "F ?Close@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c100
commands
silent
printf "F ?Compare@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002bfc0
commands
silent
printf "F ?Compare@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c580
commands
silent
printf "F ?Compare@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c3e0
commands
silent
printf "F ?Compare_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c2a0
commands
silent
printf "F ?Compare_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c5a0
commands
silent
printf "F ?Compare_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004e470
commands
silent
printf "F ?ConstructFromRes@CElRegistry %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004e9d0
commands
silent
printf "F ?ConstructFromRes@CElRegistry %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027e80
commands
silent
printf "F ?ConstructRel@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027cc0
commands
silent
printf "F ?ConstructSimilar@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ce80
commands
silent
printf "F ?Constructor_@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c1d0
commands
silent
printf "F ?Contains@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002bac0
commands
silent
printf "F ?Copy@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b960
commands
silent
printf "F ?Copy@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002bdf0
commands
silent
printf "F ?Copy_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002bc90
commands
silent
printf "F ?Copy_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c260
commands
silent
printf "F ?CountByClass@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c300
commands
silent
printf "F ?CountByGroup@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c3a0
commands
silent
printf "F ?CountByName@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c440
commands
silent
printf "F ?CountByObject@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c1f0
commands
silent
printf "F ?CountByProc@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100199f0
commands
silent
printf "F ?Create@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10062690
commands
silent
printf "F ?CreateFromRes@CCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10062750
commands
silent
printf "F ?CreateFromRes@CCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10042850
commands
silent
printf "F ?CreateFromRes@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10042a30
commands
silent
printf "F ?CreateFromRes@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004d4a0
commands
silent
printf "F ?CreateFromRes@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004d6e0
commands
silent
printf "F ?CreateFromRes@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008bde0
commands
silent
printf "F ?CreateFromRes@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008bfe0
commands
silent
printf "F ?CreateFromRes@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10051840
commands
silent
printf "F ?CreateFromRes@CHoCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10051960
commands
silent
printf "F ?CreateFromRes@CHoCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007a210
commands
silent
printf "F ?CreateFromRes@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007a330
commands
silent
printf "F ?CreateFromRes@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10080780
commands
silent
printf "F ?CreateFromRes@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100809e0
commands
silent
printf "F ?CreateFromRes@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10055100
commands
silent
printf "F ?CreateFromRes@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10055240
commands
silent
printf "F ?CreateFromRes@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1003da70
commands
silent
printf "F ?CreateFromRes@CPositioner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1003db00
commands
silent
printf "F ?CreateFromRes@CPositioner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100563d0
commands
silent
printf "F ?CreateFromRes@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10056510
commands
silent
printf "F ?CreateFromRes@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057430
commands
silent
printf "F ?CreateFromRes@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057530
commands
silent
printf "F ?CreateFromRes@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10058020
commands
silent
printf "F ?CreateFromRes@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10058120
commands
silent
printf "F ?CreateFromRes@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100587f0
commands
silent
printf "F ?CreateFromRes@CTeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100588f0
commands
silent
printf "F ?CreateFromRes@CTeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005d320
commands
silent
printf "F ?CreateFromRes@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005d530
commands
silent
printf "F ?CreateFromRes@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100252f0
commands
silent
printf "F ?CreateTTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025f10
commands
silent
printf "F ?DefCreator@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025f00
commands
silent
printf "F ?DefFormat@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025f30
commands
silent
printf "F ?DefReservedRoot@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025f20
commands
silent
printf "F ?DefType@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100080d0
commands
silent
printf "F ?DefaultMRCF@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c610
commands
silent
printf "F ?Delete@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cc30
commands
silent
printf "F ?DeleteAll@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c7b0
commands
silent
printf "F ?DeleteByClass@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c8d0
commands
silent
printf "F ?DeleteByGroup@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c9f0
commands
silent
printf "F ?DeleteByName@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cb10
commands
silent
printf "F ?DeleteByObject@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c6a0
commands
silent
printf "F ?DeleteByProc@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c070
commands
silent
printf "F ?DeleteThese@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10044870
commands
silent
printf "F ?DescendencyRes@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025480
commands
silent
printf "F ?DestroyTTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c8c0
commands
silent
printf "F ?Detach@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c900
commands
silent
printf "F ?Detach_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100078b0
commands
silent
printf "F ?DirData@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100078c0
commands
silent
printf "F ?DirTable@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ab90
commands
silent
printf "F ?Discard@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a270
commands
silent
printf "F ?Dispose@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10018ff0
commands
silent
printf "F ?EnoughSpaceOnDisk@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b630
commands
silent
printf "F ?EntryIsUsed@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b660
commands
silent
printf "F ?EntrySize@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10019020
commands
silent
printf "F ?ExpandDirectory@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023c50
commands
silent
printf "F ?FindInKTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023fc0
commands
silent
printf "F ?FindInLIt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023af0
commands
silent
printf "F ?FindInMt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023dd0
commands
silent
printf "F ?FindInTTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10016d90
commands
silent
printf "F ?FlipDirEntries@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001a010
commands
silent
printf "F ?Flush@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10018d10
commands
silent
printf "F ?FlushStructures@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017bb0
commands
silent
printf "F ?FreeE@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100252b0
commands
silent
printf "F ?FreeEntries@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b180
commands
silent
printf "F ?FreeEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10010ba0
commands
silent
printf "F ?Get@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b690
commands
silent
printf "F ?GetEntryInfo@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10019840
commands
silent
printf "F ?GetFormat@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001ac70
commands
silent
printf "F ?GetInfo@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027b20
commands
silent
printf "F ?GetMasterTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027b50
commands
silent
printf "F ?GetResEntry@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027b70
commands
silent
printf "F ?GetResEntry@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100273f0
commands
silent
printf "F ?GetResEntryName@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027a20
commands
silent
printf "F ?GetResEntryUser0@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027a40
commands
silent
printf "F ?GetResEntryUser1@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027a60
commands
silent
printf "F ?GetResEntryUser2@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027a80
commands
silent
printf "F ?GetResEntryUser3@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025b40
commands
silent
printf "F ?GetResEntryUser@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027b30
commands
silent
printf "F ?GetResTypeTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d1a0
commands
silent
printf "F ?GetSSCFSubscriberPriority@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025640
commands
silent
printf "F ?GetTTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024e90
commands
silent
printf "F ?GetTypeEntry@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1000e8c0
commands
silent
printf "F ?Get_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007900
commands
silent
printf "F ?HasMemory@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ae80
commands
silent
printf "F ?Hold@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10005490
commands
silent
printf "F ?Identify@CDiscardEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009f30
commands
silent
printf "F ?Identify@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100085d0
commands
silent
printf "F ?Identify@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007980
commands
silent
printf "F ?IsAllocated@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079a0
commands
silent
printf "F ?IsDirty@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007970
commands
silent
printf "F ?IsHeld@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007990
commands
silent
printf "F ?IsLinked@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079b0
commands
silent
printf "F ?IsReadOnly@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cff0
commands
silent
printf "F ?IsSSCFSubscriber@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10009ee0
commands
silent
printf "F ?IsValid@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008570
commands
silent
printf "F ?IsValid@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007940
commands
silent
printf "F ?IsValid@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008060
commands
silent
printf "F ?IsValid@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023ab0
commands
silent
printf "F ?KTtTypeSortP@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100448b0
commands
silent
printf "F ?LastSetupResEnv@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a640
commands
silent
printf "F ?Link@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a520
commands
silent
printf "F ?Link@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004c040
commands
silent
printf "F ?LinkSymbolReferenceTable@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004c510
commands
silent
printf "F ?LinkSymbolReferenceTable@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10054210
commands
silent
printf "F ?LinkSymbolReferenceTable@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100548f0
commands
silent
printf "F ?LinkSymbolReferenceTable@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10055890
commands
silent
printf "F ?LinkSymbolReferenceTable@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10055cd0
commands
silent
printf "F ?LinkSymbolReferenceTable@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10056ac0
commands
silent
printf "F ?LinkSymbolReferenceTable@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10056d10
commands
silent
printf "F ?LinkSymbolReferenceTable@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10091690
commands
silent
printf "F ?LinkSymbolReferenceTable@CTeCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10091950
commands
silent
printf "F ?LinkSymbolReferenceTable@CTeCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cc20
commands
silent
printf "F ?MRCFProc@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d420
commands
silent
printf "F ?Message@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cc90
commands
silent
printf "F ?MessageTo@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cc70
commands
silent
printf "F ?MessageToAll@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cc80
commands
silent
printf "F ?MessageToAllBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cda0
commands
silent
printf "F ?MessageToClass@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d120
commands
silent
printf "F ?MessageToClassBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001ce60
commands
silent
printf "F ?MessageToGroup@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d1e0
commands
silent
printf "F ?MessageToGroupBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cf20
commands
silent
printf "F ?MessageToName@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d2a0
commands
silent
printf "F ?MessageToNameBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cfe0
commands
silent
printf "F ?MessageToObject@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d360
commands
silent
printf "F ?MessageToObjectBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001cd20
commands
silent
printf "F ?MessageToProc@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001d0a0
commands
silent
printf "F ?MessageToProcBackwards@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100901e0
commands
silent
printf "F ?MostRecentAccess@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d690
commands
silent
printf "F ?MoveToSystem@CSubscriber %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10026fb0
commands
silent
printf "F ?NameToIdentity@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10018530
commands
silent
printf "F ?NavigateE@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c4e0
commands
silent
printf "F ?New@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c5c0
commands
silent
printf "F ?New@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c960
commands
silent
printf "F ?NextAccess@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bf70
commands
silent
printf "F ?OfClass@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bf50
commands
silent
printf "F ?OfEProc@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bfb0
commands
silent
printf "F ?OfGroup@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bff0
commands
silent
printf "F ?OfName@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001c030
commands
silent
printf "F ?OfObject@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10019dc0
commands
silent
printf "F ?Open@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10018660
commands
silent
printf "F ?OptimizeEFree@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10003a30
commands
silent
printf "F ?Pool@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ae50
commands
silent
printf "F ?Preserve@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10092c90
commands
silent
printf "F ?PrioritySortP@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1000d7b0
commands
silent
printf "F ?Prologue_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a950
commands
silent
printf "F ?Purge@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079d0
commands
silent
printf "F ?PurgeDisabled@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100170e0
commands
silent
printf "F ?ReadDirectoryData@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017e00
commands
silent
printf "F ?ReadE@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017f50
commands
silent
printf "F ?ReadEPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b250
commands
silent
printf "F ?ReadEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b210
commands
silent
printf "F ?ReadEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b360
commands
silent
printf "F ?ReadEntryPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b310
commands
silent
printf "F ?ReadEntryPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b3c0
commands
silent
printf "F ?ReadEntryPartial_@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b2b0
commands
silent
printf "F ?ReadEntry_@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017430
commands
silent
printf "F ?ReadTag@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001a610
commands
silent
printf "F ?Rebuild@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10001050
commands
silent
printf "F ?RecomputeChecksum@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d3c0
commands
silent
printf "F ?RecoverAllMem@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d330
commands
silent
printf "F ?RecoverMem@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d410
commands
silent
printf "F ?RecoverableMem@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002afc0
commands
silent
printf "F ?Recreated@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004eaa0
commands
silent
printf "F ?RecreatedProc@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002af50
commands
silent
printf "F ?Release@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100259a0
commands
silent
printf "F ?RemoveAllKTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024970
commands
silent
printf "F ?RemoveFromKTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024cf0
commands
silent
printf "F ?RemoveFromLIt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024750
commands
silent
printf "F ?RemoveFromMt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d0f0
commands
silent
printf "F ?RemoveFromSSCF@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024ab0
commands
silent
printf "F ?RemoveFromTTt@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10026910
commands
silent
printf "F ?RemoveResEntry@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100278e0
commands
silent
printf "F ?ResEntryIsLinked@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004eb20
commands
silent
printf "F ?ResEnv@CAppl %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100049b0
commands
silent
printf "F ?ResResult@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025200
commands
silent
printf "F ?ReserveEntries@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a290
commands
silent
printf "F ?ResetMMP@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bd50
commands
silent
printf "F ?Resize@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002afe0
commands
silent
printf "F ?Resize@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002da70
commands
silent
printf "F ?Resize@CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d9d0
commands
silent
printf "F ?Resize@CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ace0
commands
silent
printf "F ?Restore@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ab70
commands
silent
printf "F ?Revert@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002ccd0
commands
silent
printf "F ?SSCFProc@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b440
commands
silent
printf "F ?Set32@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b590
commands
silent
printf "F ?Set32_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b1a0
commands
silent
printf "F ?Set@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100085c0
commands
silent
printf "F ?SetAutoDelete@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a00
commands
silent
printf "F ?SetAutoFree@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a20
commands
silent
printf "F ?SetAutoPreserve@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a70
commands
silent
printf "F ?SetChanged@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100175e0
commands
silent
printf "F ?SetEFree@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100175b0
commands
silent
printf "F ?SetEUsed@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008b040
commands
silent
printf "F ?SetFont@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008b240
commands
silent
printf "F ?SetFont@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10078d60
commands
silent
printf "F ?SetImage@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100790a0
commands
silent
printf "F ?SetImage@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007d0f0
commands
silent
printf "F ?SetImage@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007d400
commands
silent
printf "F ?SetImage@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10040f00
commands
silent
printf "F ?SetIxColor@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10040fa0
commands
silent
printf "F ?SetIxColor@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007d810
commands
silent
printf "F ?SetIxImage@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007d8b0
commands
silent
printf "F ?SetIxImage@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10048440
commands
silent
printf "F ?SetLink@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100484a0
commands
silent
printf "F ?SetLink@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10047b60
commands
silent
printf "F ?SetPositioner@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10047bc0
commands
silent
printf "F ?SetPositioner@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a10
commands
silent
printf "F ?SetPurgeDisabled@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100079f0
commands
silent
printf "F ?SetReadOnly@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10090210
commands
silent
printf "F ?SetRecreatedProc@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027170
commands
silent
printf "F ?SetResEntryIdentity@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027560
commands
silent
printf "F ?SetResEntryName@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027aa0
commands
silent
printf "F ?SetResEntryUser0@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027ac0
commands
silent
printf "F ?SetResEntryUser1@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027ae0
commands
silent
printf "F ?SetResEntryUser2@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027b00
commands
silent
printf "F ?SetResEntryUser3@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025d20
commands
silent
printf "F ?SetResEntryUser@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10011240
commands
silent
printf "F ?SetResResult@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d260
commands
silent
printf "F ?SetSSCFSubscriberPriority@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057810
commands
silent
printf "F ?SetSeBehavior@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057880
commands
silent
printf "F ?SetSeBehavior@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005e7c0
commands
silent
printf "F ?SetSearchPath@CFragmentSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10004b80
commands
silent
printf "F ?SetSmResult@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100080e0
commands
silent
printf "F ?SetSortBy@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10008100
commands
silent
printf "F ?SetSorted@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1003de80
commands
silent
printf "F ?SetStorageP@CSuParms %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004ec50
commands
silent
printf "F ?SetSystem@CSuCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005aed0
commands
silent
printf "F ?SetTxStyle@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005af20
commands
silent
printf "F ?SetTxStyle@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005acf0
commands
silent
printf "F ?SetTxText@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005ad60
commands
silent
printf "F ?SetTxText@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10003a80
commands
silent
printf "F ?SetTypeTable@CKnownEntry %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100080f0
commands
silent
printf "F ?SetUnsorted@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a4d0
commands
silent
printf "F ?SetUserData@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b2f0
commands
silent
printf "F ?Set_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10083210
commands
silent
printf "F ?Setup@CIxImage %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100437a0
commands
silent
printf "F ?SetupDescendencyResEnv@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10061f80
commands
silent
printf "F ?SetupFromRes@CCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10062670
commands
silent
printf "F ?SetupFromRes@CCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10041a30
commands
silent
printf "F ?SetupFromRes@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10042830
commands
silent
printf "F ?SetupFromRes@CCoElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004c530
commands
silent
printf "F ?SetupFromRes@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004d480
commands
silent
printf "F ?SetupFromRes@CElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008b4f0
commands
silent
printf "F ?SetupFromRes@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008bdc0
commands
silent
printf "F ?SetupFromRes@CFoStyle %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100510e0
commands
silent
printf "F ?SetupFromRes@CHoCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10051820
commands
silent
printf "F ?SetupFromRes@CHoCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10079ba0
commands
silent
printf "F ?SetupFromRes@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007a1f0
commands
silent
printf "F ?SetupFromRes@CImCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1007efe0
commands
silent
printf "F ?SetupFromRes@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10080760
commands
silent
printf "F ?SetupFromRes@CImElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10054910
commands
silent
printf "F ?SetupFromRes@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100550e0
commands
silent
printf "F ?SetupFromRes@CPaElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1003d290
commands
silent
printf "F ?SetupFromRes@CPositioner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1003da50
commands
silent
printf "F ?SetupFromRes@CPositioner %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10055cf0
commands
silent
printf "F ?SetupFromRes@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100563b0
commands
silent
printf "F ?SetupFromRes@CRmElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10056d30
commands
silent
printf "F ?SetupFromRes@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057410
commands
silent
printf "F ?SetupFromRes@CRsElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10057930
commands
silent
printf "F ?SetupFromRes@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10058000
commands
silent
printf "F ?SetupFromRes@CSeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10058360
commands
silent
printf "F ?SetupFromRes@CTeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100587d0
commands
silent
printf "F ?SetupFromRes@CTeElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005c090
commands
silent
printf "F ?SetupFromRes@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005d300
commands
silent
printf "F ?SetupFromRes@CTxElement %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a2c0
commands
silent
printf "F ?SetupLink@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100049a0
commands
silent
printf "F ?SharedResTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10062830
commands
silent
printf "F ?Size@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a60
commands
silent
printf "F ?Size_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10004990
commands
silent
printf "F ?SmResult@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004ead0
commands
silent
printf "F ?SpObjectsEnv@CAppl %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100078f0
commands
silent
printf "F ?SpPersistency_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a0f0
commands
silent
printf "F ?SpPreserve@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a200
commands
silent
printf "F ?SpPreserve_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029f20
commands
silent
printf "F ?SpRead@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023690
commands
silent
printf "F ?SpReadPost_@CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10022f30
commands
silent
printf "F ?SpReadPost_@CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100078e0
commands
silent
printf "F ?SpReadPost_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a010
commands
silent
printf "F ?SpRestore@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a1e0
commands
silent
printf "F ?SpRestore_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029fa0
commands
silent
printf "F ?SpWrite@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023710
commands
silent
printf "F ?SpWritePost_@CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100231f0
commands
silent
printf "F ?SpWritePost_@CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023090
commands
silent
printf "F ?SpWritePre_@CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002dce0
commands
silent
printf "F ?SpoolFRef@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100766f0
commands
silent
printf "F ?StorageP@CImage %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023790
commands
silent
printf "F ?StorageP@CMasterTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10085db0
commands
silent
printf "F ?StorageP@COutlineFont %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023350
commands
silent
printf "F ?StorageP@CResTypeTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1008c9d0
commands
silent
printf "F ?StorageP@CSpGradient %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029e80
commands
silent
printf "F ?StorageP@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004ea90
commands
silent
printf "F ?StorageP@CSuParms %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100052f0
commands
silent
printf "F ?StorageProc@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024f70
commands
silent
printf "F ?SubMasterTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100250e0
commands
silent
printf "F ?SubResource@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002cde0
commands
silent
printf "F ?SubToEntry@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10024fd0
commands
silent
printf "F ?SubTypeTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10027ff0
commands
silent
printf "F ?Subscribe@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100295b0
commands
silent
printf "F ?Subscribe@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d0a0
commands
silent
printf "F ?SubscribeToSSCF@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10092c80
commands
silent
printf "F ?SubscriberSortP@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10003a40
commands
silent
printf "F ?SubscribersCF@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001bd70
commands
silent
printf "F ?Swap@CCmSystem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c5e0
commands
silent
printf "F ?Swap@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002c5c0
commands
silent
printf "F ?Swap@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002da20
commands
silent
printf "F ?Swap@CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d8d0
commands
silent
printf "F ?Swap@CSubscriber %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10001040
commands
silent
printf "F ?System@CSuCreation %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1004eb40
commands
silent
printf "F ?System@CSubscriber %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10023ad0
commands
silent
printf "F ?TTtNameSortP@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10090d10
commands
silent
printf "F ?TeBegin@CTeCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10090300
commands
silent
printf "F ?TeBeginWin32_@CTeCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10090320
commands
silent
printf "F ?TeBegin_@CTeCanvas %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10010b90
commands
silent
printf "F ?TotalUnits@CSpoolTable %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a510
commands
silent
printf "F ?Touch@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10026ad0
commands
silent
printf "F ?UniqueIdentity@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a7d0
commands
silent
printf "F ?Unlink@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1000e8e0
commands
silent
printf "F ?Unsorted@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10025190
commands
silent
printf "F ?UnsubMasterTable@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100251a0
commands
silent
printf "F ?UnsubResource@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10028270
commands
silent
printf "F ?Unsubscribe@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10029650
commands
silent
printf "F ?Unsubscribe@CSpoolEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10007a30
commands
silent
printf "F ?Update@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001af50
commands
silent
printf "F ?UseEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001afe0
commands
silent
printf "F ?UseFreeEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d490
commands
silent
printf "F ?UsedLogicalMem@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d450
commands
silent
printf "F ?UsedMem@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002a4c0
commands
silent
printf "F ?UserData@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10016f60
commands
silent
printf "F ?ValidateHeader@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10019410
commands
silent
printf "F ?ValidateOpen@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002aa70
commands
silent
printf "F ?Write@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002d4d0
commands
silent
printf "F ?WriteAll@CSpoolSys %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10017280
commands
silent
printf "F ?WriteDirectoryData@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10018190
commands
silent
printf "F ?WriteE@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100182e0
commands
silent
printf "F ?WriteEPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b460
commands
silent
printf "F ?WriteEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b420
commands
silent
printf "F ?WriteEntry@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b570
commands
silent
printf "F ?WriteEntryPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b520
commands
silent
printf "F ?WriteEntryPartial@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b5d0
commands
silent
printf "F ?WriteEntryPartial_@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1001b4c0
commands
silent
printf "F ?WriteEntry_@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x10016e40
commands
silent
printf "F ?WriteHeader@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100174f0
commands
silent
printf "F ?WriteTag@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b6e0
commands
silent
printf "F ?Zero@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1002b820
commands
silent
printf "F ?Zero_@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x100d3144
commands
silent
printf "F ?accesses@CSpoolMem %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005f510
commands
silent
printf "F ?call_@CPdProc %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1005f560
commands
silent
printf "F ?call_@CPdProc %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009aa04
commands
silent
printf "F ?kDfCreator@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009a1fc
commands
silent
printf "F ?kDfFormat@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009aa00
commands
silent
printf "F ?kDfFormat@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009aa08
commands
silent
printf "F ?kDfType@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009a1f8
commands
silent
printf "F ?kIdentify@CCmFile %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
break *0x1009aa0c
commands
silent
printf "F ?kReservedRoot@CResourceEnv %x %x %x\n", *(int*)($esp+4), *(int*)($esp+8), *(int*)($esp+12)
cont
end
