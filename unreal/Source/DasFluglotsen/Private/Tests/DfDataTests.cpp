#include "Misc/AutomationTest.h"
#include "Data/DfDatabase.h"

#if WITH_DEV_AUTOMATION_TESTS

// Run in the editor: Tools > Session Frontend > Automation > "DasFluglotsen.Data".
// Or headless:  UnrealEditor-Cmd.exe DasFluglotsen.uproject -ExecCmds="Automation RunTests DasFluglotsen.Data; Quit" -unattended -nullrhi
IMPLEMENT_SIMPLE_AUTOMATION_TEST(FDfDataLoadTest, "DasFluglotsen.Data.LoadTablesAndAirports",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::ClientContext | EAutomationTestFlags::ProductFilter)

bool FDfDataLoadTest::RunTest(const FString& Parameters)
{
	FDfDatabase Db;
	const FString Dir = FDfDatabase::DefaultDataDir();
	TestTrue(TEXT("tables load"), Db.LoadTables(Dir));
	TestEqual(TEXT("airport count"), Db.AirportIndex.Num(), 28);
	TestEqual(TEXT("airline count"), Db.Airlines.Num(), 64);
	TestEqual(TEXT("aircraft type count"), Db.AircraftTypes.Num(), 10);

	for (const FDfAirportSummary& S : Db.AirportIndex)
	{
		FDfAirport A;
		if (!TestTrue(FString::Printf(TEXT("%s loads"), *S.Icao), FDfDatabase::LoadAirport(Dir, S.Icao, A))) { continue; }
		TestEqual(FString::Printf(TEXT("%s runway count"), *S.Icao), A.Runways.Num(), S.NumRunways);
		TestTrue(FString::Printf(TEXT("%s has taxi graph"), *S.Icao), A.TaxiNodes.Num() > 0 && A.TaxiEdges.Num() > 0);
	}
	return true;
}

#endif
