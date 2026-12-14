using UnrealBuildTool;

public class DasFluglotsen : ModuleRules
{
	public DasFluglotsen(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;

		PublicDependencyModuleNames.AddRange(new string[]
		{
			"Core", "CoreUObject", "Engine", "InputCore", "EnhancedInput",
			"Json", "JsonUtilities", "UMG", "Slate", "SlateCore",
			"ProceduralMeshComponent", "ImageWrapper"
		});
	}
}
