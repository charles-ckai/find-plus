using find_plus.Common.Search;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection.PortableExecutable;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.Searchs
{
	public class TextSearch : SearchBase, ISearch
	{

		public TextSearch( SearchManager searchManager) : base(searchManager)
		{
		}

		public static string[] Extensions => new string[] { ".txt", ".csv", ".json", ".xml", ".html", ".log", ".md", ".cfg", ".ini", ".bat", ".sql", ".py", ".js", ".css", ".rb", ".cpp", ".h", ".java", ".php", ".pl", ".sh", ".c", ".cs", ".vb", ".as", ".asm", ".lisp", ".lua", ".matlab", ".perl", ".r", ".swift", ".ts", ".yaml", ".toml", ".jsx", ".tsx", ".html", ".ejs", ".hbs", ".scss", ".sass", ".less", ".svg", ".tsv", ".ts", ".jsx", ".tsx", ".tex", ".yaml", ".toml", ".bat", ".ini", ".conf", ".gitignore", ".htaccess", ".properties", ".yml", ".jsonc", ".gradle", ".groovy", ".mdx", ".vue", ".yarnrc", ".npmrc", ".flowconfig", ".lock", ".project", ".pro", ".rule", ".ruleset", ".angular-cli.json", ".browserslistrc", ".buckconfig", ".cargo", ".circleci", ".classpath", ".cmd", ".codestyle", ".codetemplate", ".codeworker", ".coffee", ".composer", ".cpp", ".editorconfig", ".editorsettings", ".env", ".eslintrc", ".eslintignore", ".firebaserc", ".gitattributes", ".gitconfig", ".gitkeep", ".gitmodules", ".gitpod", ".gitpod.yml", ".gridsome", ".husky", ".idea", ".jest", ".jsbeautify", ".jshint", ".jsinc", ".jscsrc", ".jshintignore", ".jslint", ".jsstyle", ".jstyleson", ".json.min", ".json5", ".junit", ".karma", ".kt", ".latex", ".library", ".lint", ".lints", ".log", ".markdown", ".module", ".npmignore", ".npm-init", ".nvmrc", ".pmd", ".pom", ".properties", ".props", ".puppet", ".pyc", ".pyi", ".python", ".raw", ".rs", ".rtf", ".ruby-version", ".sass-cache", ".sav", ".scss", ".scssc", ".scssmap", ".sh-session", ".sln", ".style", ".stylelintrc", ".svelte", ".svn", ".svnignore", ".tags", ".tags_sorted_by_file", ".tags_sorted_by_name", ".test", ".textile", ".todo", ".tsbuildinfo", ".tsv", ".txt", ".typings", ".unitypackage", ".vagrantfile", ".vbproj", ".vscodeignore", ".vsscc", ".vssettings", ".vssscc", ".vstemplate", ".vstemplateg", ".watchmanconfig", ".webpack", ".webmanifest", ".xcodeproj", ".xsl", ".xslt", ".yaml", ".yml", ".yo-rc.json" };

		public void StartSearch(SearchFileInfo searchFileInfo)
		{
			fileInfo = searchFileInfo;
			if (!File.Exists(fileInfo.FullPath)||string.IsNullOrWhiteSpace(fileInfo.Keywords)) return;
			using FileStream fileStream = new FileStream(fileInfo.FullPath, FileMode.Open);
			using StreamReader sr = new StreamReader(fileStream);
			sr.ReadLine();
			int currentLine = 1;
			string line;
			while ((line = sr.ReadLine()) != null)
			{
				
				currentLine++;
				var index = line.IndexOf(fileInfo.Keywords, fileInfo.MatchCase ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase);

				if (index <= -1) continue;

				var result = new SearchMatch()
				{
					FullPath = fileInfo.FullPath,
					BeforeString = line.Substring(index > 10 ? index - 10 : 0, index + 1),
					LineNumber = currentLine,
					MatchString = line.Substring(index, fileInfo.Keywords.Length),
					AfterString = line.Substring(index, index + 10 > line.Length ? line.Length - index : 10),

				};
				AddMatch(result);
			}

		}
	}
}
