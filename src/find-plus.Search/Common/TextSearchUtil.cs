using find_plus.Common.Search;
using Syncfusion.OCRProcessor;
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search.Common
{
	public class TextSearchUtil
	{
		public static List<int> SearchInText(string str, string keyword, StringComparison stringComparison,bool isMatchAllWord)
		{
			var resultIndexs = new List<int>();
			if(string.IsNullOrWhiteSpace(keyword)|| string.IsNullOrWhiteSpace(str)) return resultIndexs;

			if (isMatchAllWord)
			{
				string[] words = str.Split(new char[] { ' ', ',', '!', '?' }, StringSplitOptions.RemoveEmptyEntries);
				

				for (int i = 0; i < words.Length; i++)
				{
					if (string.Equals(words[i], keyword, StringComparison.OrdinalIgnoreCase))
					{
						resultIndexs.Add(i);
					}
				}
				return resultIndexs;
			}
			int startIndex = 0;
			while (startIndex < str.Length)
			{
				int index = str.IndexOf(keyword, startIndex, stringComparison);
				if (index == -1)
				{
					break;
				}
				resultIndexs.Add(index);
				
				startIndex = index + keyword.Length;
			}
			return resultIndexs;
		}

		public static List<SearchTextMatch> GetSearchMatches(string str, SearchFileInfo fileInfo)
		{
			var trimStr=str;
			var indexs = SearchInText(trimStr, fileInfo.Keywords, fileInfo.MatchCase ? StringComparison.Ordinal : StringComparison.OrdinalIgnoreCase, fileInfo.MatchWholeWord);
			var results = new List<SearchTextMatch>();
			if (indexs == null || indexs.Count <= 0)
				return results;

			foreach (var index in indexs)
			{
				var result = new SearchTextMatch()
				{
					FullPath = fileInfo.FullPath,
					MatchString = trimStr.Substring(index, fileInfo.Keywords.Length),
					BeforeString = (index == 0 ? string.Empty : trimStr.Substring(index > 20 ? index - 20 : 0, index > 20 ? 20 : index))?.Trim(),

					AfterString = (trimStr.Substring(index + fileInfo.Keywords.Length, trimStr.Length - index - fileInfo.Keywords.Length > 20 ? 20 : trimStr.Length - index - fileInfo.Keywords.Length))?.Trim(),
					WordIndex = index
				};
				results.Add(result);
			}
			return results;
		}
	}
}
