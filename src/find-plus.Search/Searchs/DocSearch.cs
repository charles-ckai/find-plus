using find_plus.Common.Search;
using Syncfusion.DocIO;
using Syncfusion.DocIO.DLS;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.Searchs
{
	public class DocSearch : SearchBase, ISearch
	{
		public static string[] Extensions => new string[] { ".doc", ".docx",".rtf" };

		public DocSearch(SearchManager searchManager) : base(searchManager)
		{
		}

		public void StartSearch(SearchFileInfo searchFileInfo, CancellationToken cancellationToken)
		{
			fileInfo = searchFileInfo;
			if (!File.Exists(fileInfo.FullPath)) return;
			FileStream fileStreamPath = new FileStream(fileInfo.FullPath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
			//Opens an existing document from file system through constructor of WordDocument class
			using (WordDocument document = new WordDocument(fileStreamPath, FormatType.Automatic))
			{
				var texts = document.FindAll(searchFileInfo.Keywords, searchFileInfo.MatchCase, searchFileInfo.MatchWholeWord);

				if (texts == null)
					return;
				foreach (var text in texts)
				{
					var ranges = text.GetRanges();
					foreach (var range in ranges)
					{
						
					}
				}
				foreach (WSection section in document.Sections)
				{
					
					//Accesses the Body of section where all the contents in document are apart
					WTextBody sectionBody = section.Body;
					
					IterateTextBody(sectionBody);
					WHeadersFooters headersFooters = section.HeadersFooters;
					//Consider that OddHeader and OddFooter are applied to this document
					//Iterates through the TextBody of OddHeader and OddFooter
					IterateTextBody(headersFooters.OddHeader);
					IterateTextBody(headersFooters.OddFooter);
				}
				MemoryStream stream = new MemoryStream();
				document.Save(stream, FormatType.Docx);
				//Closes the Word document
				document.Close();
			}
		}
		private static void IterateTextBody(WTextBody textBody)
		{
			//Iterates through each of the child items of WTextBody
			for (int i = 0; i < textBody.ChildEntities.Count; i++)
			{
				//IEntity is the basic unit in DocIO DOM. 
				//Accesses the body items (should be either paragraph, table or block content control) as IEntity
				IEntity bodyItemEntity = textBody.ChildEntities[i];
				//A Text body has 3 types of elements - Paragraph, Table and Block Content Control
				//Decides the element type by using EntityType
				switch (bodyItemEntity.EntityType)
				{
					case EntityType.Paragraph:
						WParagraph paragraph = bodyItemEntity as WParagraph;


						

						//Checks for particular style name and removes the paragraph from DOM
						if (paragraph.StyleName == "MyStyle")
						{
							int index = textBody.ChildEntities.IndexOf(paragraph);
							textBody.ChildEntities.RemoveAt(index);
						}
						break;
					case EntityType.Table:
						//Table is a collection of rows and cells
						//Iterates through table's DOM
						IterateTable(bodyItemEntity as WTable);
						break;
					case EntityType.BlockContentControl:
						BlockContentControl blockContentControl = bodyItemEntity as BlockContentControl;
						
						//Iterates to the body items of Block Content Control.
						IterateTextBody(blockContentControl.TextBody);
						break;
					case EntityType.Comment:
						break;
				}
			}
		}
		private static void IterateTable(WTable table)
		{
			//Iterates the row collection in a table
			foreach (WTableRow row in table.Rows)
			{
				
				//Iterates the cell collection in a table row
				foreach (WTableCell cell in row.Cells)
				{
					//Table cell is derived from (also a) TextBody
					//Reusing the code meant for iterating TextBody
					IterateTextBody(cell);
				}
			}
		}
	}
}
