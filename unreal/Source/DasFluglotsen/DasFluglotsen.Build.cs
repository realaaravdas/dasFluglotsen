using UnrealBuildTool;

public class DasFluglotsen : ModuleRules
{
	public DasFluglotsen(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		bUseUnity = false;                     // plain-C++ core files (Dfl/) must not be merged with Unreal files
		PublicIncludePaths.Add(ModuleDirectory); // lets code say #include "Dfl/sim_api.h"

		PublicDependencyModuleNames.AddRange(new string[]
		{
			"Core", "CoreUObject", "Engine", "InputCore", "EnhancedInput",
			"Json", "JsonUtilities", "UMG", "Slate", "SlateCore",
			"ProceduralMeshComponent", "ImageWrapper", "ApplicationCore"
		});
	}
}
