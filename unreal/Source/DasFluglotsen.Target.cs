using UnrealBuildTool;
using System.Collections.Generic;

public class DasFluglotsenTarget : TargetRules
{
	public DasFluglotsenTarget(TargetInfo Target) : base(Target)
	{
		Type = TargetType.Game;
		DefaultBuildSettings = BuildSettingsVersion.Latest;
		IncludeOrderVersion = EngineIncludeOrderVersion.Latest;
		ExtraModuleNames.Add("DasFluglotsen");
	}
}
