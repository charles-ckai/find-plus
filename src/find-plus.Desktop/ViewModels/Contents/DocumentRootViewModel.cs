using CommunityToolkit.Mvvm.ComponentModel;
using ICSharpCode.AvalonEdit.Document;
using ICSharpCode.AvalonEdit.Highlighting;
using ICSharpCode.AvalonEdit.Utils;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Desktop.ViewModels.Contents
{
	public partial class DocumentRootViewModel : ObservableObject
	{
		[ObservableProperty]
		private TextDocument document;

		[ObservableProperty]
		private bool isDirty;

		[ObservableProperty]
		private string filePath;

		[ObservableProperty]
		private bool isReadOnly;

		[ObservableProperty]
		private string isReadOnlyReason;

		[ObservableProperty]
		private IHighlightingDefinition highlightingDefinition;
		public bool LoadDocument(string paramFilePath)
		{
			if (File.Exists(paramFilePath))
			{
				var hlManager = HighlightingManager.Instance;

				Document = new TextDocument();
				string extension = System.IO.Path.GetExtension(paramFilePath);
				HighlightingDefinition = hlManager.GetDefinitionByExtension(extension);

				IsDirty = false;
				IsReadOnly = false;

				// Check file attributes and set to read-only if file attributes indicate that
				if ((System.IO.File.GetAttributes(paramFilePath) & FileAttributes.ReadOnly) != 0)
				{
					IsReadOnly = true;
					IsReadOnlyReason = "This file cannot be edit because another process is currently writting to it.\n" +
									   "Change the file access permissions or save the file in a different location if you want to edit it.";
				}

				using (FileStream fs = new FileStream(paramFilePath, FileMode.Open, FileAccess.Read, FileShare.Read))
				{
					using (StreamReader reader = FileReader.OpenStream(fs, Encoding.UTF8))
					{
						Document = new TextDocument(reader.ReadToEnd());
					}
				}

				FilePath = paramFilePath;

				return true;
			}

			return false;
		}
	}
}
